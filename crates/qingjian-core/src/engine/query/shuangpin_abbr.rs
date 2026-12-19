//! 双拼简拼与双拼 + 简拼混输：字节偏移音节 DAG 解码与省略代价裁决。
//!
//! 双拼下每个位置至多衍生两类边：
//! - 2 键完整双拼边（`js` → `jiong`，代价 `0.0`，兼容模糊音与自定义双拼一键多韵）；
//! - 1 键简拼边（`j` → `j…`、`a` → `a…`，代价 [`SHUANGPIN_ABBR_EDGE_PENALTY`]）。
//!
//! 整段统一跑一次字节偏移 Viterbi（复用独立 `abbr_span_cache` 与词库 `has_longer` 剪枝），
//! 避免按位置暴力枚举斐波那契级组合；选出的前若干条完整覆盖且含简拼的读法转成
//! [`shuangpin::Decoded`] 并入 `decode_readings`，下游词级查找、整句重排、知意对齐与上屏精确消费天然复用。

use qingjian_dictionary::SyllablePattern;

use crate::engine::Learner;
use crate::engine::decoded::EngineDecoded;
use crate::sentence::{self, LatticeEdge, LatticePath};
use crate::shuangpin::{Decoded, Unit};
use crate::{Engine, Segmentation};

/// 纯双拼完整可解时，每条 1 键简拼边的省略代价（nat）：
/// 将一个 2 键完整双拼音节拆成两个 1 键简拼边（多 1 个音节）共扣 `2 × 4.0 = 8.0` nat。
/// 实测高频完整双拼词/句（`nihc` 你好、`dajx` 大家、`womf` 我们、`kdfa` 开发）与混拼（`ni'h'c` 你还吃等）
/// 的静态语言模型分差加上该惩罚后，纯双拼稳居首位；而纯双拼无合理词句时（如小鹤 `jsji` 的 `jiong'ji` 囧及，
/// 约 −21 nat），混拼高频整词（`j's'ji` 计算机，约 −8.5 − 8.0 = −16.5 nat）能自然反超到首位。
pub(in crate::engine) const SHUANGPIN_ABBR_EDGE_PENALTY: f64 = 4.0;

/// 纯双拼已出现不可解断尾（无完整双拼读法可保护）时的 1 键简拼边省略代价（nat）：
/// 低于完整双拼时的 [`SHUANGPIN_ABBR_EDGE_PENALTY`]，让 4 键纯简拼高频词（`zgrm` / `vgrm` → 中国人民）
/// 胜过偶然跨边界的 3 字混拼（`z'guan'm` 主管们）以及冷门邻键纠错（`zeng'tian` 增添），
/// 同时仍高于高频 2 字双拼纠错（`kdaf` / `kdfq` → 开发），不架空双拼断尾纠错。
pub(in crate::engine) const SHUANGPIN_RESCUE_EDGE_PENALTY: f64 = 1.25;

/// 双拼简拼 DAG 允许的最长输入键数：超过时跳过混拼搜索，避免极端超长串拖慢按键响应。
const MAX_ABBR_DAG_KEYS: usize = 32;

/// 从 DAG 里最多提取几条与已有纯双拼读法不同的简拼/混拼读法并入 `readings`。
const ABBR_DAG_MAX_READINGS: usize = 2;

/// DAG 内部搜索保留的路径数（多留几条方便跳过与纯双拼相同的路径及去重同边界）。
const ABBR_DAG_SEARCH_K: usize = 6;

/// DAG 搜索束宽上限：在双拼简拼这种低分支比词图上 12 足够保住最优解且保持低延迟。
const ABBR_DAG_BEAM_WIDTH: usize = 12;

/// DAG 搜索中简拼格子的词库候选上限（只用主/领域/用户词库，跳过 127 万条补充词库以提速）。
const ABBR_DAG_ABBR_SPAN_LIMIT: usize = 8;

/// DAG 搜索中完整双拼格子的词库候选上限。
const ABBR_DAG_FULL_SPAN_LIMIT: usize = 6;

/// 非断尾模式下，简拼/混拼路径落后最优纯双拼路径超过该分差（nat）时直接剪掉，
/// 避免必输的混拼读法进入下游触发多余的整句重算与查词。
const ABBR_DAG_KEEP_MARGIN: f64 = 4.0;

/// 开启「始终允许简拼」时，顺带按精确整词检查纯简拼读法的最大键数（如 `jsj` → 计算机）。
const MAX_PURE_ABBR_WORD_KEYS: usize = 5;

/// 断尾兜底模式下跳过整段英文词的最短字母数（如 `hello` / `rust` / `world`）：
/// 避免默认未开启「始终允许简拼」时把常见英文词强拆成双拼+简拼混拼。
const RESCUE_SKIP_ENGLISH_MIN_LEN: usize = 4;

/// DAG 上的一条逻辑音节边，用于回溯重构 [`Decoded`] 单元。
struct AbbrEdge {
    from: usize,
    to: usize,
    keys: String,
    pinyin: String,
    complete: bool,
}

/// 切分在双拼读法比较时的简拼省略代价：每个不完整音节按当前是否存在完整双拼读法扣对应代价。
/// 纯完整双拼与全拼读法代价为 `0.0`；奇数键末尾落单（`2+1`）扣 1 份，拆成 `1+1+1` 扣 3 份（净差 2 份）。
pub(in crate::engine) fn shuangpin_abbr_reading_penalty(
    segmentation: &Segmentation,
    has_complete_reading: bool,
) -> f64 {
    let unit = if has_complete_reading {
        SHUANGPIN_ABBR_EDGE_PENALTY
    } else {
        SHUANGPIN_RESCUE_EDGE_PENALTY
    };
    (segmentation.incomplete_count() as f64) * unit
}

impl Engine {
    /// 为双拼输入生成简拼 / 双拼+简拼混拼补充读法（返回 `(Decoded, 扣除省略代价后的路径分)`）。
    ///
    /// - `rescue_only == true`（默认关闭 `shuangpin_abbreviation` 时的断尾兜底）：
    ///   仅当整段不是常见英文词，且 DAG 路径里至少有一个覆盖了简拼位置的多字词时才返回，
    ///   防止把真正敲错的断尾（如 `kdfl`）硬拼成散单字吞掉 `tail` 与键位提示。
    /// - `rescue_only == false`（开启 `shuangpin_abbreviation`）：
    ///   2 键输入走 O(1) 纯简拼快速路径；3 键及以上走字节偏移音节 DAG，与纯双拼共同竞争。
    pub(in crate::engine) fn shuangpin_abbr_readings(
        &self,
        keys: &str,
        existing: &[EngineDecoded],
        rescue_only: bool,
    ) -> Vec<(EngineDecoded, f64)> {
        let Some(layout) = self.shuangpin.as_deref() else {
            return Vec::new();
        };
        if self.zhuyin || keys.is_empty() {
            return Vec::new();
        }
        let chars: Vec<char> = keys.chars().collect();
        if chars.len() > MAX_ABBR_DAG_KEYS {
            return Vec::new();
        }
        // 非分隔符键必须属于当前双拼方案键位（如智能 ABC 的 `i`/`u` 或微软/搜狗的 `;` 不能单独作简拼，
        // 但可作为 2 键双拼边的韵母键参与混拼，如智能 ABC `jsji` → `j's'ji`），且整串至少含一个声母键以排除纯元音 `ae`
        let mut non_sep = 0usize;
        let mut has_initial = false;
        for &ch in &chars {
            if ch == '\'' {
                continue;
            }
            if !layout.is_key(ch) {
                return Vec::new();
            }
            if layout.initial(ch).is_some() {
                has_initial = true;
            }
            non_sep += 1;
        }
        if non_sep < 2 || !has_initial {
            return Vec::new();
        }
        // 断尾兜底模式下不强拆随包英文词（如 `hello`、`world`、`rust`）
        if rescue_only
            && non_sep >= RESCUE_SKIP_ENGLISH_MIN_LEN
            && self
                .english
                .as_ref()
                .is_some_and(|words| words.get(keys).is_some())
        {
            return Vec::new();
        }
        // 2 键开启始终简拼：直接 O(1) 生成纯简拼读法（`zg` → `z'g`、`vg` → `zh'g`），免跑 DAG
        if !rescue_only && non_sep == 2 {
            return layout
                .decode_initials_str(keys)
                .filter(|decoded| !existing.iter().any(|e| e.pinyin() == decoded.pinyin()))
                .map(|decoded| vec![(EngineDecoded::Shuangpin(decoded), f64::NEG_INFINITY)])
                .unwrap_or_default();
        }

        let has_complete_existing = existing.iter().any(EngineDecoded::is_complete);
        let edge_penalty = if rescue_only || !has_complete_existing {
            SHUANGPIN_RESCUE_EDGE_PENALTY
        } else {
            SHUANGPIN_ABBR_EDGE_PENALTY
        };

        let n = chars.len();
        let mut raw_edges: Vec<Vec<AbbrEdge>> = (0..n).map(|_| Vec::new()).collect();
        let mut expanded_storage: Vec<(usize, usize, f64, crate::fuzzy::Expanded)> = Vec::new();
        let mut edge_map: Vec<Vec<usize>> = (0..n).map(|_| Vec::new()).collect();

        for i in 0..n {
            if chars[i] == '\'' {
                continue;
            }
            let first = chars[i];
            let next_after_one = skip_char_separators(&chars, i + 1);

            // 1. 2 键完整双拼边（代价 0.0，支持模糊音与自定义双拼一键多韵）
            if i + 1 < n && chars[i + 1] != '\'' {
                let second = chars[i + 1];
                let options = layout.pairs(first, second, &self.fuzzy);
                if !options.is_empty() {
                    let pair_keys: String = [first, second].iter().collect();
                    let next_after_two = skip_char_separators(&chars, i + 2);
                    for pinyin in options {
                        let expanded = self.fuzzy.expand(&[SyllablePattern::complete(&pinyin)]);
                        let raw_index = raw_edges[i].len();
                        raw_edges[i].push(AbbrEdge {
                            from: i,
                            to: next_after_two,
                            keys: pair_keys.clone(),
                            pinyin,
                            complete: true,
                        });
                        edge_map[i].push(raw_index);
                        expanded_storage.push((i, next_after_two, 0.0, expanded));
                    }
                }
            }

            // 2. 1 键简拼边（声母或零声母首键，带省略代价）
            if let Some(partial) = layout.partial(first) {
                let expanded = self.fuzzy.expand(&[SyllablePattern::prefix(&partial)]);
                let raw_index = raw_edges[i].len();
                raw_edges[i].push(AbbrEdge {
                    from: i,
                    to: next_after_one,
                    keys: first.to_string(),
                    pinyin: partial,
                    complete: false,
                });
                edge_map[i].push(raw_index);
                expanded_storage.push((i, next_after_one, edge_penalty, expanded));
            }
        }

        let start_vertex = skip_char_separators(&chars, 0);
        if start_vertex >= n {
            return Vec::new();
        }
        // `convert_lattice_paths_detailed` 从顶点 0 起跑；如有前导 `'` 则整体向左平移 start_vertex
        let graph_len = n - start_vertex;
        let mut graph: Vec<Vec<LatticeEdge<'_>>> = (0..graph_len).map(|_| Vec::new()).collect();
        let mut graph_to_raw: Vec<Vec<usize>> = (0..graph_len).map(|_| Vec::new()).collect();
        let mut per_vertex_cursor = vec![0usize; n];
        for (from, to, penalty, expanded) in &expanded_storage {
            if *from < start_vertex {
                continue;
            }
            let raw_idx = edge_map[*from][per_vertex_cursor[*from]];
            per_vertex_cursor[*from] += 1;
            if let Some(patterns) = expanded.positions().into_iter().next() {
                let g_from = *from - start_vertex;
                let g_to = *to - start_vertex;
                graph[g_from].push(LatticeEdge {
                    to: g_to,
                    patterns,
                    penalty: *penalty,
                    aux: None,
                });
                graph_to_raw[g_from].push(raw_idx);
            }
        }

        // DAG 搜索只查主词库 / 领域词库 / 用户词（跳过 127 万条补充词库 general.qj），
        // 既避免生僻补充词把正常双拼拉偏，又把简拼前缀扫描量压减约 80%；
        // 一旦选出值得竞争的简拼读法，下游标准词级查找与整句转换仍查全量词库。
        let dictionaries: Vec<_> = self
            .all_dictionaries()
            .into_iter()
            .filter(|d| !d.is_secondary())
            .collect();
        let mut dag_limits = self.search_limits;
        dag_limits.span_candidates = dag_limits.span_candidates.min(ABBR_DAG_FULL_SPAN_LIMIT);
        dag_limits.abbreviated_span_candidates = dag_limits
            .abbreviated_span_candidates
            .min(ABBR_DAG_ABBR_SPAN_LIMIT);
        dag_limits.beam_width = dag_limits.beam_width.min(ABBR_DAG_BEAM_WIDTH);
        let input = sentence::SearchInput::new(
            &dictionaries,
            &*self.language_model,
            self.personal(),
            |text| self.learner.weight(text),
            |_, _| 0.0,
        )
        .with_limits(dag_limits);
        let paths = sentence::convert_lattice_paths_detailed(
            &input,
            &graph,
            dag_limits.beam_width,
            ABBR_DAG_SEARCH_K,
            false,
            &mut self.abbr_span_cache.borrow_mut(),
        );

        let lead_score = paths
            .first()
            .filter(|p| p.end == graph_len && !p.conversion.has_placeholder())
            .map(|p| p.conversion.score);

        let mut results: Vec<(EngineDecoded, f64)> = Vec::new();
        for path in paths {
            if results.len() >= ABBR_DAG_MAX_READINGS {
                break;
            }
            if path.end != graph_len || path.conversion.has_placeholder() {
                continue;
            }
            // 纯双拼完整时，大幅落后最优路径的混拼读法直接丢弃，省去下游二次整句转换与查词
            if !rescue_only
                && has_complete_existing
                && lead_score
                    .is_some_and(|lead| path.conversion.score < lead - ABBR_DAG_KEEP_MARGIN)
            {
                continue;
            }
            let resolved: Vec<&AbbrEdge> = path
                .edges
                .iter()
                .filter_map(|&(g_from, g_edge)| {
                    let raw_idx = *graph_to_raw.get(g_from)?.get(g_edge)?;
                    raw_edges.get(g_from + start_vertex)?.get(raw_idx)
                })
                .collect();
            if resolved.is_empty() || resolved.iter().all(|e| e.complete) {
                continue;
            }
            // 断尾兜底模式下要求路径里至少有一个多字词覆盖了简拼位，避免散单字强拼吞掉非法断尾
            if rescue_only && !has_multi_char_word_covering_abbr(&path, &resolved) {
                continue;
            }
            let decoded = build_decoded(&chars, start_vertex, &resolved);
            let already_present = existing.iter().any(|e| e.pinyin() == decoded.pinyin())
                || results.iter().any(|(e, _)| e.pinyin() == decoded.pinyin());
            if already_present {
                continue;
            }
            results.push((EngineDecoded::Shuangpin(decoded), path.conversion.score));
        }

        // 短输入（3–5 键，如 `jsj` 计算机）开启「始终允许简拼」且纯简拼正好命中主/用户词库整词时，
        // 即使被 1+2 混拼在 DAG 中拉开了分差，也补一条纯简拼读法进候选（不取代主切分，方便选词与记忆）
        if !rescue_only
            && (3..=MAX_PURE_ABBR_WORD_KEYS).contains(&non_sep)
            && results.len() < ABBR_DAG_MAX_READINGS
            && let Some(pure) = layout.decode_initials_str(keys)
            && !existing.iter().any(|e| e.pinyin() == pure.pinyin())
            && !results.iter().any(|(e, _)| e.pinyin() == pure.pinyin())
            && let Some(seg) = pure.segmentation()
        {
            let patterns = seg.patterns();
            let expanded = self.fuzzy.expand(&patterns);
            let positions = expanded.positions();
            let has_primary_exact = dictionaries
                .iter()
                .any(|d| !d.lookup_exact_alt(&positions).is_empty());
            let abbr_key = format!(
                "{}{}",
                crate::engine::ABBREVIATION_CHOICE_PREFIX,
                seg.joined("")
            );
            let has_chosen_secondary = !has_primary_exact
                && self.learner.has_choices_for(&abbr_key)
                && self
                    .all_dictionaries()
                    .into_iter()
                    .filter(|d| d.is_secondary())
                    .any(|d| {
                        d.lookup_exact_alt(&positions)
                            .iter()
                            .any(|hit| self.learner.choice_weight(&abbr_key, hit.text) > 0)
                    });
            if has_primary_exact || has_chosen_secondary {
                results.push((EngineDecoded::Shuangpin(pure), f64::NEG_INFINITY));
            }
        }
        results
    }
}

/// 跳过从 `index` 开始的连续 `'` 分隔符，返回下一个有效键位置。
fn skip_char_separators(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && chars[index] == '\'' {
        index += 1;
    }
    index
}

/// 把 DAG 回溯得到的边序列还原为 [`Decoded`]，按原输入精确保留中间与首尾的 `'` 分隔符。
fn build_decoded(chars: &[char], start_vertex: usize, edges: &[&AbbrEdge]) -> Decoded {
    let mut units = Vec::with_capacity(edges.len() + 2);
    for _ in 0..start_vertex {
        units.push(Unit::separator());
    }
    for edge in edges {
        units.push(Unit {
            keys: edge.keys.clone(),
            pinyin: edge.pinyin.clone(),
            complete: edge.complete,
        });
        let key_end = edge.from + edge.keys.chars().count();
        for &ch in &chars[key_end..edge.to] {
            if ch == '\'' {
                units.push(Unit::separator());
            }
        }
    }
    Decoded::new(units, String::new())
}

/// 路径中是否存在至少一个多字词覆盖到了至少一条简拼边（`!edge.complete`）：
/// 断尾兜底时用于区分真简拼/混拼词句（`zgrm` → 中国人民、`jbtmtq` → 今天明天天气）与敲错乱码（`kdfl`）。
fn has_multi_char_word_covering_abbr(path: &LatticePath, edges: &[&AbbrEdge]) -> bool {
    let mut edge_pos = 0usize;
    for word in &path.conversion.words {
        let len = word.syllables.len();
        let end = (edge_pos + len).min(edges.len());
        if word.text.chars().count() >= 2 && edges[edge_pos..end].iter().any(|e| !e.complete) {
            return true;
        }
        edge_pos = end;
    }
    false
}
