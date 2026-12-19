//! 词图上的最优路径：bigram Viterbi + 束搜索。
//!
//! 状态只按前一个词分（束宽内），个人三元要的前二词取前驱节点的回指（它那条最优路径上的前一个词）：
//! 不扩状态，代价是三元上下文是近似的，个人数据量下够用。

use qingjian_dictionary::{Match, SyllablePattern};

use super::{
    Context, Conversion, EMITTED_SPAN_POOL, LanguageModel, MAX_WORD_SYLLABLES, MIN_PARTIAL_LETTERS,
    NBEST_HISTORIES, Personal, SECONDARY_PENALTY, SearchInput, SearchLimits, SentenceWord,
    SpanCache, SpanWord, TONE_PENALTY, fallback_log_prob, kept_hits, reading_cost,
    transition_log_prob,
};
use crate::ranking::path_weight_bonus;
use crate::zhuyin::tone;

mod diverse;
mod lattice;
mod splice;

pub use lattice::{
    LatticePath, convert_lattice, convert_lattice_paths, convert_lattice_paths_detailed,
};

/// 词库里没有的孤立音节（罕见音节没有单字）按这个 log 概率兜底，让路径总能走通。
const UNKNOWN_LOG_PROB: f64 = -30.0;

/// 这么多音节以上才拼接备选（见 `splice`）：短句的 n-best 本来就覆盖得到各处，再拼进来的那些
/// 除一处外都与最优路径同字，选词模型整组打分时等于给最优路径多投几票，没上文时首选反而掉。
const MIN_SPLICED_SYLLABLES: usize = 13;

/// 一条部分路径的末尾节点。
struct Node {
    /// 这个词从第几个音节开始。
    start: usize,

    /// 词。
    text: String,

    /// 词的音节。
    syllables: Vec<String>,

    /// 到此为止的累计得分。
    score: f64,

    /// 前驱在 `nodes[start]` 里的下标；`start == 0` 时无意义。
    back: usize,

    /// 是占位音节。
    placeholder: bool,

    /// 到此为止路径上模糊音 / 敲错变体的代价之和（已从 `score` 里扣掉，另记一份给调用方判断路径是不是原样）。
    penalty: f64,

    /// 这个词不在语言模型里时的兜底 log 概率：拼接备选时给它换个前词重算转移（见 [`splice`]）。
    fallback: f64,

    /// 静态语言模型里的词编号缓存（支持按编号查询的模型用）。
    word_id: Option<u32>,

    /// 静态语言模型里 `(earlier, self)` 的预解析二元历史编号（剪枝后只对存活前驱填一次）。
    history: Option<u32>,
}

/// 把音节序列转成最可能的词序列。`positions` 每个位置是若干写法（第一种是敲的，其余是模糊音 / 敲错变体），
/// 打分用的词库、模型、个人数据与搜索规模在 `input` 里；`cache` 是格子候选的缓存
/// （调用方保证它与词库、`weight`、`personal`、`cost` 一致，这些一变就清）。
///
/// 简拼位置（`w x q`）按前缀取词：每个格子的候选会多得多，由语言模型在路径上分辨。
/// 全拼句子末尾落单的声母也当前缀读（`youdiandongx` → 有点东西）；落单的单元音（i / u）与短于
/// 两个字母的其他前缀多半是没打完的韵母，不算它；前面已有简拼的句子里末尾单字母就是一个音节。
pub fn convert<W, C>(
    input: &SearchInput<'_, W, C>,
    positions: &[Vec<SyllablePattern<'_>>],
    cache: &mut SpanCache,
) -> Option<Conversion>
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    convert_paths(input, positions, false, 1, cache)
        .into_iter()
        .next()
}

/// 同 [`convert`]，但全拼句子末尾的单字母也当一个音节读（`huo z…` → 或者）：
/// 给「整段拼音读法」与别的读法比分用，比分要两边覆盖同样多的字母。
pub fn convert_whole<W, C>(
    input: &SearchInput<'_, W, C>,
    positions: &[Vec<SyllablePattern<'_>>],
    cache: &mut SpanCache,
) -> Option<Conversion>
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    convert_paths(input, positions, true, 1, cache)
        .into_iter()
        .next()
}

/// 得分最高的前 `k` 条路径（按得分降序，文本相同的只留一条）：给备选整句与神经重打分用。`keep_partial` 为真时同 [`convert_whole`]。
/// `k == 1`（或束宽为 1）时每个词只留最优的一条来路（经典 Viterbi）；
/// `k > 1` 且束宽大于 1 时每个词保留前 `NBEST_HISTORIES.min(k)` 条来路（无模型 3–6 音节只留 2–3 条），
/// 否则共享同一个结尾词、前缀不同的备选整句（如 `陈/趁 + 后台`、`钢网/刚忘 + 说了`）在 DP 阶段就会被剪光；
/// 句子够长（`MIN_SPLICED_SYLLABLES`）时还沿最优路径的每个词界拼出只在一处不同的备选（`splice`），并按改动处排开（`diverse`）：
/// 末尾节点回溯出的那批多半只差句尾一两个字，长句中间拿不准的地方要靠拼接的才有备选。
/// 注音的声调按 [`TONE_PENALTY`] 给格子选词打折、给路径扣分；`input.emission` 是选词模型按音节出的字分，加在词上。
pub fn convert_paths<W, C>(
    input: &SearchInput<'_, W, C>,
    positions: &[Vec<SyllablePattern<'_>>],
    keep_partial: bool,
    k: usize,
    cache: &mut SpanCache,
) -> Vec<Conversion>
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    let Some((last, head)) = positions.split_last() else {
        return Vec::new();
    };
    let Some(&last) = last.first() else {
        return Vec::new();
    };
    let abbreviated_head = head.iter().any(|p| p.first().is_none_or(|t| !t.complete));
    let positions = if keep_partial
        || last.complete
        || abbreviated_head
        || last.text.len() >= MIN_PARTIAL_LETTERS
        // 全拼句末尾落单的声母当简拼音节（`youdiandongx` → 有点东西）；落单的单元音（i / u）
        // 更可能是没打完的韵母，仍不算它。a / o / e 在切分器里就是完整音节，走不到这里
        || crate::parser::INITIALS.contains(&last.text)
    {
        positions
    } else {
        head
    };
    let n = positions.len();
    if n == 0 || k == 0 {
        return Vec::new();
    }
    let limits = input.limits;
    // 按调用方要几条判断：只要 1 条（单候选/纠错比分）时每个词只留最优的一条来路（经典 Viterbi）；
    // 需要多条备选整句（`k > 1`）时每个词保留前 `NBEST_HISTORIES.min(k)` 条来路，
    // 否则共享同一个结尾词、前缀不同的整句（如 `陈/趁 + 后台`、`钢网/刚忘 + 说了`）在 DP 阶段就会被剪光。
    let histories = if k > 1 && limits.beam_width > 1 {
        NBEST_HISTORIES.min(k)
    } else {
        1
    };
    let total: f64 = input
        .dictionaries
        .iter()
        .map(|d| d.total_frequency() as f64)
        .sum::<f64>()
        .max(1.0);
    let log_total = total.ln();

    let supports_ids = input.model.lookup_word_id("").is_some();

    // nodes[i]：覆盖前 i 个音节、以某个词结尾的部分路径；nodes[0] 是虚拟起点
    let mut nodes: Vec<Vec<Node>> = (0..=n).map(|_| Vec::new()).collect();
    nodes[0].push(Node {
        start: 0,
        text: String::new(),
        syllables: Vec::new(),
        score: 0.0,
        back: 0,
        placeholder: false,
        penalty: 0.0,
        fallback: 0.0,
        word_id: None,
        history: None,
    });
    for start in 0..n {
        prune(&mut nodes[start], limits.beam_width, histories);
        if nodes[start].is_empty() {
            continue;
        }
        if supports_ids && start > 0 {
            populate_histories(&mut nodes, start, input.model);
        }
        let mut any = false;
        for end in start + 1..=n.min(start + MAX_WORD_SYLLABLES) {
            let span = &positions[start..end];
            let span_tones = input.tones.get(start..end).unwrap_or(&[]);
            let span_aux = input.aux_constraints.get(start..end).unwrap_or(&[]);
            let has_aux = !input.aux_codes.is_empty() && span_aux.iter().any(Option::is_some);
            let limit = span_limit(span, &limits);
            let (hits, has_longer) = if has_aux {
                cache.get_or_insert_step(SpanCache::aux_key(span, span_aux), || {
                    span_candidates_with_step(
                        input,
                        span,
                        start,
                        span_tones,
                        span_aux,
                        limit + EMITTED_SPAN_POOL,
                    )
                })
            } else {
                cache.get_or_insert_step_toned(span, span_tones, || {
                    span_candidates_with_step(
                        input,
                        span,
                        start,
                        span_tones,
                        &[],
                        limit + EMITTED_SPAN_POOL,
                    )
                })
            };
            if !hits.is_empty() {
                any = true;
                for (_, hit) in kept_hits(&hits, limit, start, input.emission) {
                    let bonus = path_weight_bonus((input.weight)(&hit.text), end - start);
                    let fallback =
                        fallback_log_prob(&hit.text, hit.frequency, hit.secondary, log_total);
                    let emitted = (input.emission)(start, &hit.text, &hit.syllables);
                    let delta = bonus - hit.penalty - hit.tone - hit.reading + emitted;
                    let word_id = if supports_ids {
                        input.model.lookup_word_id(&hit.text).flatten()
                    } else {
                        None
                    };
                    if histories == 1 {
                        let (score, back) = best_predecessor(
                            &nodes,
                            start,
                            &hit.text,
                            word_id,
                            supports_ids,
                            input.model,
                            input.personal,
                            fallback,
                        );
                        let penalty = nodes[start][back].penalty + hit.penalty;
                        nodes[end].push(Node {
                            start,
                            text: hit.text.clone(),
                            syllables: hit.syllables.clone(),
                            score: score + delta,
                            back,
                            placeholder: false,
                            penalty,
                            fallback,
                            word_id,
                            history: None,
                        });
                    } else {
                        for (score, back) in predecessors(
                            &nodes,
                            start,
                            &hit.text,
                            word_id,
                            supports_ids,
                            input.model,
                            input.personal,
                            fallback,
                            histories,
                        ) {
                            let penalty = nodes[start][back].penalty + hit.penalty;
                            nodes[end].push(Node {
                                start,
                                text: hit.text.clone(),
                                syllables: hit.syllables.clone(),
                                score: score + delta,
                                back,
                                placeholder: false,
                                penalty,
                                fallback,
                                word_id,
                                history: None,
                            });
                        }
                    }
                }
            }
            if !has_longer {
                break;
            }
        }
        // 这个音节连单字都查不到：用音节本身占位，别让整句断掉
        if !any {
            let text = positions[start][0].text;
            let (score, back) = best_predecessor(
                &nodes,
                start,
                text,
                None,
                false,
                &NoModel,
                Personal::NONE,
                UNKNOWN_LOG_PROB,
            );
            let penalty = nodes[start][back].penalty;
            let word_id = if supports_ids {
                input.model.lookup_word_id(text).flatten()
            } else {
                None
            };
            nodes[start + 1].push(Node {
                start,
                text: text.to_owned(),
                syllables: vec![text.to_owned()],
                score,
                back,
                placeholder: true,
                penalty,
                fallback: UNKNOWN_LOG_PROB,
                word_id,
                history: None,
            });
        }
    }
    prune(&mut nodes[n], limits.beam_width, histories);
    if nodes[n].is_empty() {
        return Vec::new();
    }
    let mut paths: Vec<Conversion> = Vec::with_capacity(k.min(nodes[n].len()));
    for index in 0..nodes[n].len() {
        if paths.len() >= k {
            break;
        }
        let conversion = backtrack(&nodes, n, index, input.model);
        if !paths.iter().any(|p| p.text == conversion.text) {
            paths.push(conversion);
        }
    }
    if histories > 1 && n >= MIN_SPLICED_SYLLABLES {
        paths.extend(splice::spliced(&nodes, n, k, input.model, input.personal));
        paths.sort_by(|a, b| b.score.total_cmp(&a.score));
        let mut seen = std::collections::HashSet::new();
        paths.retain(|p| seen.insert(p.text.clone()));
        diverse::spread(&mut paths);
        paths.truncate(k);
    }
    paths
}

/// 沿一条最终路径的词序与兜底 log 概率从左到右算静态语言模型得分。
/// 放到回溯 / 拼接出口只对最终留下的路径算一次，省去词图里大量被剪掉的节点上的重复模型查询。
fn path_static_score<'a>(
    nodes: impl IntoIterator<Item = &'a Node>,
    model: &dyn LanguageModel,
) -> f64 {
    let mut static_score = 0.0;
    let mut previous: Option<&str> = None;
    for node in nodes {
        let step = if node.placeholder {
            UNKNOWN_LOG_PROB
        } else {
            model
                .log_prob(previous, &node.text)
                .unwrap_or(node.fallback)
        };
        static_score += step;
        previous = Some(node.text.as_str());
    }
    static_score
}

/// 从 `nodes[position][index]` 回溯出整条路径。
fn backtrack(
    nodes: &[Vec<Node>],
    mut position: usize,
    mut index: usize,
    model: &dyn LanguageModel,
) -> Conversion {
    let score = nodes[position][index].score;
    let penalty = nodes[position][index].penalty;
    let mut chain: Vec<&Node> = Vec::new();
    while position > 0 {
        let node = &nodes[position][index];
        chain.push(node);
        position = node.start;
        index = node.back;
    }
    chain.reverse();
    let static_score = path_static_score(chain.iter().copied(), model);
    let mut words: Vec<SentenceWord> = Vec::with_capacity(chain.len());
    let mut text = String::new();
    let mut syllables = Vec::new();
    for node in chain {
        text.push_str(&node.text);
        syllables.extend(node.syllables.iter().cloned());
        words.push(SentenceWord {
            text: node.text.clone(),
            syllables: node.syllables.clone(),
            placeholder: node.placeholder,
        });
    }
    Conversion {
        text,
        syllables,
        words,
        score,
        static_score,
        penalty,
    }
}

/// 占位音节不问语言模型。
struct NoModel;

impl LanguageModel for NoModel {
    fn log_prob(&self, _previous: Option<&str>, _word: &str) -> Option<f64> {
        None
    }
}

/// 一个格子里的候选词：所有词库的精确命中，按词频（加用户选择次数与个人出现次数，替代写法命中的按代价打折）取前 `limit` 个。
/// 个人次数只在这里保证用户常用的同音词进得了格子，不进路径打分（那是 n-gram 的事）；
/// 打折让敲错变体命中的词只在原样命中不够多时才进格子，而常用词（关系）即使打折也留得住。
/// `tones` 是这个格子那几位的声调；`limit` 给 `usize::MAX` 就是不截断（诊断用），名额见 [`span_limit`]。
pub(super) fn span_candidates<W, C>(
    input: &SearchInput<'_, W, C>,
    span: &[Vec<SyllablePattern<'_>>],
    start: usize,
    tones: &[Option<u8>],
    limit: usize,
) -> Vec<SpanWord>
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    span_candidates_with_step(input, span, start, tones, &[], limit).0
}

/// 同 [`span_candidates`]，同时合并全部词库的 `has_longer`，供词图扩展在无更长词时提前剪枝。
fn span_candidates_with_step<W, C>(
    input: &SearchInput<'_, W, C>,
    span: &[Vec<SyllablePattern<'_>>],
    start: usize,
    tones: &[Option<u8>],
    aux_span: &[Option<&str>],
    limit: usize,
) -> (Vec<SpanWord>, bool)
where
    W: Fn(&str) -> u32,
    C: Fn(usize, &str) -> f64,
{
    let alternatives = span.iter().any(|p| p.len() > 1);
    let has_tones = tones.iter().any(Option::is_some);
    let filter_aux = !input.aux_codes.is_empty() && aux_span.iter().any(Option::is_some);
    // 得分先算好再排：单字母简拼的格子能命中几千条，比较器里每次查两张表会让排序占掉十几毫秒
    // 词频 0 的生僻字不进词图，用户自己选过的除外：`keneng` 按 `ken eng` 切时有了 鞥 就会读出 肯鞥，压过敲错边读出的 可能
    let mut has_longer = false;
    // 边查边截：超过 `compact_at` 条就按得分去重留前 `keep` 条，留量是最终 `limit` 的两倍，多出的一半留给后面的同字去重
    let keep = limit.saturating_mul(2).max(16);
    let compact_at = keep.saturating_mul(8).max(512);
    let mut scored: Vec<(f64, f64, f64, Match<'_>)> = Vec::new();
    for dictionary in input.dictionaries {
        // 同一键下的全部同音词共用 `m.pinyin`，缓存上一次的拼写代价避免重复按空格切分
        let mut cached_pinyin: &str = "";
        let mut cached_penalty: f64 = 0.0;
        let longer = dictionary.visit_exact_alt_step(span, |m| {
            let seen = (input.weight)(m.text) + input.personal.count(m.text);
            if m.frequency == 0 && seen == 0 {
                return;
            }
            if filter_aux && !lattice::matches_word_aux(input.aux_codes, m.text, aux_span) {
                return;
            }
            let penalty = if !alternatives {
                0.0
            } else if m.pinyin == cached_pinyin {
                cached_penalty
            } else {
                let p = m
                    .syllables()
                    .enumerate()
                    .map(|(index, syllable)| (input.cost)(start + index, syllable))
                    .sum::<f64>();
                cached_pinyin = m.pinyin;
                cached_penalty = p;
                p
            };
            let tone = if has_tones {
                f64::from(tone::cost(m.text, m.syllables(), tones)) * TONE_PENALTY
            } else {
                0.0
            };
            // 补充词库的片段多，不打折会把敲错边上的常用词（`zanen` 的 咱们）挤出格子
            let discount = if penalty == 0.0 && tone == 0.0 && !m.secondary {
                1.0
            } else {
                let secondary = if m.secondary { -SECONDARY_PENALTY } else { 0.0 };
                (-(penalty + tone + secondary)).exp()
            };
            let score = f64::from(m.frequency.max(1)) * (1.0 + f64::from(seen)) * discount;
            scored.push((score, penalty, tone, m));
            if scored.len() >= compact_at {
                scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
                scored.dedup_by(|a, b| a.3.text == b.3.text);
                scored.truncate(keep);
            }
        });
        has_longer |= longer;
    }
    scored.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    scored.dedup_by(|a, b| a.3.text == b.3.text);
    scored.truncate(limit);
    let words = scored
        .into_iter()
        .map(|(_, penalty, tone, hit)| SpanWord {
            text: hit.text.to_owned(),
            syllables: hit.syllables().map(str::to_owned).collect(),
            frequency: hit.frequency,
            secondary: hit.secondary,
            penalty,
            tone,
            reading: reading_cost(&hit),
        })
        .collect();
    (words, has_longer)
}

/// 一个格子最多留几个词：有简拼位置的多留（`h` 下有 和 / 好 / 会 / 还 / 很 …… 几十个常用字）。
pub(super) fn span_limit(span: &[Vec<SyllablePattern<'_>>], limits: &SearchLimits) -> usize {
    if span.iter().any(|p| p.iter().any(|t| !t.complete)) {
        limits.abbreviated_span_candidates
    } else {
        limits.span_candidates
    }
}

/// 剪枝后为 `nodes[start]` 的存活节点预解析三元模型二元历史编号。
fn populate_histories(nodes: &mut [Vec<Node>], start: usize, model: &dyn LanguageModel) {
    let count = nodes[start].len();
    for i in 0..count {
        let prev_start = nodes[start][i].start;
        let prev_back = nodes[start][i].back;
        let word_id = nodes[start][i].word_id;
        let history = word_id.and_then(|prev_id| {
            let at_sentence_second = prev_start == 0;
            let earlier = (!at_sentence_second)
                .then(|| nodes[prev_start][prev_back].word_id)
                .flatten();
            model.trigram_history(earlier, prev_id, at_sentence_second)
        });
        nodes[start][i].history = history;
    }
}

/// 节点上的转移得分：支持词编号的模型直接走缓存 ID + 二元历史快路径，免去每个前驱上的重复词表二分。
#[allow(clippy::too_many_arguments)]
fn node_transition(
    nodes: &[Vec<Node>],
    start: usize,
    index: usize,
    word: &str,
    word_id: Option<u32>,
    supports_ids: bool,
    model: &dyn LanguageModel,
    personal: Personal<'_>,
    fallback: f64,
) -> f64 {
    let context = predecessor_context(nodes, start, index);
    if supports_ids {
        let previous = &nodes[start][index];
        let base = model
            .log_prob_trigram_by_id(
                start > 0,
                previous.start == 0,
                previous.word_id,
                previous.history,
                word_id,
            )
            .unwrap_or(fallback);
        personal.blend(context, word, base)
    } else {
        transition_log_prob(model, personal, context, word, fallback)
    }
}

/// 在 `nodes[start]` 的前驱里挑让 `word` 得分最高的前 `histories` 条，按得分降序返回 (累计得分, 前驱下标)。
/// 转移概率先问静态模型（不认识就用词库兜底值），再与个人 n-gram 插值；前二词是前驱自己的前驱（回指）。
#[allow(clippy::too_many_arguments)]
fn predecessors(
    nodes: &[Vec<Node>],
    start: usize,
    word: &str,
    word_id: Option<u32>,
    supports_ids: bool,
    model: &dyn LanguageModel,
    personal: Personal<'_>,
    fallback: f64,
    histories: usize,
) -> Vec<(f64, usize)> {
    if histories == 1 {
        return vec![best_predecessor(
            nodes,
            start,
            word,
            word_id,
            supports_ids,
            model,
            personal,
            fallback,
        )];
    }
    let mut all: Vec<(f64, usize)> = (0..nodes[start].len())
        .map(|index| {
            let score = nodes[start][index].score
                + node_transition(
                    nodes,
                    start,
                    index,
                    word,
                    word_id,
                    supports_ids,
                    model,
                    personal,
                    fallback,
                );
            (score, index)
        })
        .collect();
    all.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    all.truncate(histories);
    all
}

/// `nodes[start][index]` 作前驱时的上下文：前词是它，前二词是它的回指。
fn predecessor_context(nodes: &[Vec<Node>], start: usize, index: usize) -> Context<'_> {
    if start == 0 {
        return Context::START;
    }
    let previous = &nodes[start][index];
    Context {
        previous: Some(previous.text.as_str()),
        earlier: (previous.start > 0).then(|| nodes[previous.start][previous.back].text.as_str()),
    }
}

/// 让 `word` 得分最高的那条前驱，返回 (累计得分, 前驱下标)。
#[allow(clippy::too_many_arguments)]
fn best_predecessor(
    nodes: &[Vec<Node>],
    start: usize,
    word: &str,
    word_id: Option<u32>,
    supports_ids: bool,
    model: &dyn LanguageModel,
    personal: Personal<'_>,
    fallback: f64,
) -> (f64, usize) {
    let mut best = (f64::NEG_INFINITY, 0);
    for (index, previous) in nodes[start].iter().enumerate() {
        let score = previous.score
            + node_transition(
                nodes,
                start,
                index,
                word,
                word_id,
                supports_ids,
                model,
                personal,
                fallback,
            );
        if score > best.0 {
            best = (score, index);
        }
    }
    best
}

/// 按得分降序只留束宽 × `histories` 条，同一个词（同起点同文本）最多留 `histories` 条来路。
/// `beam_width` 见 [`SearchLimits::beam_width`]。
fn prune(nodes: &mut Vec<Node>, beam_width: usize, histories: usize) {
    nodes.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let limit = beam_width * histories;
    if histories > 1 {
        let mut seen: std::collections::HashMap<(usize, String), usize> =
            std::collections::HashMap::with_capacity(limit.min(nodes.len()));
        let mut kept = 0usize;
        nodes.retain(|node| {
            if kept >= limit {
                return false;
            }
            let count = seen.entry((node.start, node.text.clone())).or_default();
            *count += 1;
            if *count <= histories {
                kept += 1;
                true
            } else {
                false
            }
        });
    } else {
        nodes.truncate(limit);
    }
}

#[cfg(test)]
mod tests;
