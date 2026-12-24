//! 整段拼写纠错：找一处编辑的纠正并按个人敲错表打折。

use crate::engine::keys::reads_as_typed;
use crate::engine::{Learner, TIED_SEGMENTATIONS};
use crate::sentence::Conversion;
use crate::shuangpin::{Layout, shuangpin_adjacent};
use crate::touch_hint::TouchHint;
use crate::{Correction, Engine, Segmentation, correction, parser};

/// 原样读得通时，按落点提示纠正后要比原样多出的得分（nat）。
const SPATIAL_EDGE_WIN_MARGIN: f64 = 0.5;

impl Engine {
    /// 这段作用域生效的拼写纠正（带缓存）：拼音不像话、用户没对它回车原样上屏过、
    /// 且一处编辑后能凑出至少一个两音节词时，取整句转换得分最高的那个纠正。
    pub(super) fn active_correction(&self, scope: &str) -> Option<Correction> {
        if self.zhuyin || self.nine_key || self.stroke {
            return None;
        }
        // 形码敲的是字根编码，不是拼音；混输下码长以内可能是编码，超过码长才只剩拼音
        if let Some(code) = &self.code
            && (!self.phonetic || scope.len() <= code.code_length)
        {
            return None;
        }
        let has_hints = self.composition.has_touch_hints();
        if !has_hints
            && let Some((cached_scope, cached)) = self.correction_cache.borrow().as_ref()
            && cached_scope == scope
        {
            return cached.clone();
        }
        let found = if let Some(layout) = self.shuangpin.as_deref() {
            self.find_shuangpin_correction(scope, layout)
        } else {
            self.find_correction(scope)
        };
        if !has_hints {
            *self.correction_cache.borrow_mut() = Some((scope.to_owned(), found.clone()));
        }
        found
    }

    /// 双拼断尾 / 退化简拼时的轻量纠错：
    /// 正常双拼（含末尾等待第二键）完全不触发；仅当出现非法音节断尾或整串退化为纯声母简拼时，
    /// 尝试「相邻两键换位」与「断尾处的键盘物理邻键替换」，用整句语言模型得分裁决。
    fn find_shuangpin_correction(&self, scope: &str, layout: &Layout) -> Option<Correction> {
        if !self.spelling_correction
            || !(correction::MIN_LETTERS..=correction::MAX_LETTERS).contains(&scope.len())
            || !scope.chars().all(|c| layout.is_key(c))
            || self.learner.raw_count(scope) > 0
        {
            return None;
        }
        if self
            .english
            .as_ref()
            .is_some_and(|english| english.get(scope).is_some())
        {
            return None;
        }
        // 双拼同时接受全拼时，整段已是合法完整全拼或双拼+全拼混输就不纠
        if self.shuangpin_full_pinyin && self.shuangpin_mixed_is_complete(scope) {
            return None;
        }
        let orig = layout.decode_fuzzy(scope, &self.fuzzy);
        let pure_initials = orig.tail().is_empty()
            && !orig.units().is_empty()
            && orig
                .units()
                .iter()
                .all(|u| !u.complete && !u.is_separator());
        // 正常双拼（整段完整，或只有末尾 1 键在等韵母）照原样读；整段完整又有落点提示的只试那一键
        if orig.tail().is_empty() && !pure_initials {
            if orig.is_complete() && self.composition.has_touch_hints() {
                return self.find_shuangpin_spatial_edge_correction(scope, layout, &orig);
            }
            return None;
        }

        let chars: Vec<char> = scope.chars().collect();
        let n = chars.len();
        let mut variants: Vec<(correction::Edit, String, crate::Segmentation)> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();

        // 1. 相邻两键换位：允许整段完整，或仅末尾 1 键待补（手快按反时不必等下一个音节打完）
        for i in 0..n - 1 {
            if chars[i] == chars[i + 1] {
                continue;
            }
            let mut next = chars.clone();
            next.swap(i, i + 1);
            let candidate: String = next.iter().collect();
            if !seen.insert(candidate.clone()) {
                continue;
            }
            let decoded = layout.decode_fuzzy(&candidate, &self.fuzzy);
            if !decoded.tail().is_empty() {
                continue;
            }
            let Some(seg) = decoded.segmentation() else {
                continue;
            };
            let ok = seg.syllables.len() >= 2
                && (seg.incomplete_count() == 0
                    || (seg.incomplete_count() == 1 && seg.last_is_partial()));
            if ok {
                variants.push((
                    correction::Edit::Transpose {
                        index: i,
                        first: chars[i],
                        second: chars[i + 1],
                    },
                    candidate,
                    seg,
                ));
            }
        }

        // 2. 断尾处的物理邻键替换：要求替换后全部音节完整
        let break_pos = if orig.tail().is_empty() {
            0
        } else {
            chars.len().saturating_sub(orig.tail().chars().count())
        };
        let mut positions = Vec::with_capacity(3);
        if break_pos > 0 {
            positions.push(break_pos - 1);
        }
        if break_pos < n {
            positions.push(break_pos);
        }
        if break_pos + 1 < n {
            positions.push(break_pos + 1);
        }
        let alphabet: Vec<char> = ('a'..='z')
            .chain(layout.uses_semicolon().then_some(';'))
            .collect();
        for pos in positions {
            let from = chars[pos];
            for &to in &alphabet {
                if to == from || !shuangpin_adjacent(from, to) {
                    continue;
                }
                let mut next = chars.clone();
                next[pos] = to;
                let candidate: String = next.iter().collect();
                if !seen.insert(candidate.clone()) {
                    continue;
                }
                let decoded = layout.decode_fuzzy(&candidate, &self.fuzzy);
                if !decoded.is_complete() {
                    continue;
                }
                let Some(seg) = decoded.segmentation() else {
                    continue;
                };
                if seg.syllables.len() >= 2 && seg.incomplete_count() == 0 {
                    variants.push((
                        correction::Edit::Substitute { index: pos, from },
                        candidate,
                        seg,
                    ));
                }
            }
        }

        // 若有完全完整的变体，优先只在完整变体中挑（避免残缺换位靠高频前缀抢走完整解）
        if variants.iter().any(|(_, _, s)| s.incomplete_count() == 0) {
            variants.retain(|(_, _, s)| s.incomplete_count() == 0);
        }

        let hints = self.composition.scope_touch_hints();
        let mut best: Option<(f64, f64, Correction)> = None;
        for (edit, corrected, segmentation) in variants {
            let Some(conversion) = self.convert_sentence(&segmentation.patterns(), false) else {
                continue;
            };
            if conversion.has_placeholder() {
                continue;
            }
            let transpose = matches!(edit, correction::Edit::Transpose { .. });
            let spatial = spatial_edit_cost(&edit, &corrected, hints);
            let mut cost = self.typo_costs.correction_cost(transpose, 0);
            let mut undiscounted_cost = self.typo_costs.correction_cost(false, 0);
            if let Some(s) = spatial {
                cost = cost.min(s);
                undiscounted_cost = undiscounted_cost.min(s);
            }
            let score = conversion.score - cost;
            let undiscounted = conversion.score - undiscounted_cost;
            if best.as_ref().is_none_or(|(b, _, _)| score > *b) {
                best = Some((
                    score,
                    undiscounted,
                    Correction {
                        original: scope.to_owned(),
                        corrected,
                        edit,
                        segmentation,
                    },
                ));
            }
        }
        let (_, undiscounted, found) = best?;
        // 退化为纯声母简拼或断尾可由高质量简拼/混拼救活（如 `vgrm` / `zgrm` → 中国人民）时，
        // 只有纠正后明显胜过原简拼读法才纠；真正敲错且无可靠简拼词句的断尾（`kdaf`/`kdfq`）直接救活
        if pure_initials {
            let raw_score = orig
                .segmentation()
                .and_then(|seg| self.convert_sentence(&seg.patterns(), false))
                .filter(|conversion| !conversion.has_placeholder())
                .map(|conversion| conversion.score);
            if raw_score.is_some_and(|raw| undiscounted <= raw) {
                return None;
            }
        } else {
            let rescue = self.shuangpin_abbr_readings(scope, &[], true);
            let raw_score = rescue.into_iter().find_map(|(decoded, _)| {
                let seg = decoded.segmentation()?;
                // 关闭「始终允许简拼」时，仅当断尾输入本身就是纯简拼词（如 `vgrm`/`zgrm` → 中国人民）
                // 才与断尾纠错比分；带完整双拼的混拼（如 `kdaf`/`kdfq`）让位给 1 步换位/邻键纠错
                if !self.shuangpin_abbreviation
                    && seg.syllables.iter().any(|syllable| syllable.complete)
                {
                    return None;
                }
                let penalty = crate::engine::query::shuangpin_abbr_reading_penalty(&seg, false);
                self.convert_sentence(&seg.patterns(), false)
                    .filter(|conversion| !conversion.has_placeholder())
                    .map(|conversion| conversion.score - penalty)
            });
            if raw_score.is_some_and(|raw| undiscounted <= raw) {
                return None;
            }
        }
        tracing::debug!(
            original = %found.original,
            corrected = %found.corrected,
            "shuangpin spelling correction applied"
        );
        Some(found)
    }

    pub(super) fn find_correction(&self, scope: &str) -> Option<Correction> {
        if !self.spelling_correction
            || !correction::eligible(scope)
            || self.learner.raw_count(scope) > 0
        {
            return None;
        }
        // 整段就是个英文词（hello）：用户多半在打英文，别把它「纠」成 喝了哦
        if self
            .english
            .as_ref()
            .is_some_and(|english| english.get(scope).is_some())
        {
            return None;
        }
        let (segmentations, tail) = self.segment_longest_prefix(scope).ok()?;
        // 敲的拼音个个音节都完整（`shabi`、`nihaoa`）就照原样读，不拿整段换成别的拼音；
        // 整句里按敲错边读出的那条只当备选（[`Self::plain_sentence`]）。有落点提示的只试那一键（`eomen` → `women`）
        if tail.is_empty() && segmentations.iter().any(reads_as_typed) {
            if self.composition.has_touch_hints() {
                return self.find_pinyin_spatial_edge_correction(scope, &segmentations);
            }
            return None;
        }
        // 不像话的拼音试全部一处编辑；末尾单字母的只试相邻换位（`mingtain` → `mingtian`），其余合法拼音不碰
        let candidates = if correction::unlikely_pinyin(segmentations.first(), tail) {
            correction::candidates(scope)
        } else if correction::trailing_single_letter(segmentations.first()) {
            correction::transposition_candidates(scope)
        } else {
            return None;
        };
        // 原样前面的音节个个完整、只有末尾停着落单声母（词图按简拼放行的那种，见 #619）时，
        // 纠正后末尾仍残缺的变体不参与：`henhaobook` 在 `book` 内部换位凑出 `hen hao o bo k…`，
        // 两种读法都通顺，只是用字频投机赢过原样，会把英文尾 `book` 整条挤掉（很好book → 很好哦伯克）。
        // 用户多半下一键就补韵母，残尾对残尾的比较没有意义。末位是完整音节（`nihoa` → `nihao`）
        // 或前面本来就有残缺音节（`mignt` 中间夹着 g，换位后头部从不通变通顺）的都不受影响
        let clean_head_with_lone_initial = segmentations.first().is_some_and(|best| {
            let n = best.syllables.len();
            n >= 2
                && best.syllables[..n - 1].iter().all(|s| s.complete)
                && best.last_is_partial()
                && best.syllables[n - 1].text.len() == 1
                && parser::INITIALS.contains(&best.syllables[n - 1].text.as_str())
        });
        // 每个纠正扣一次编辑的代价，接受过同样的 (敲的, 要的) 音节对越多次扣得越少（个人敲错表）。
        // 相邻换位的折扣只在纠正之间比较时用（`mignti` 换位成 `mingti` 胜过换字母成 `mianti`），
        // 与原样比时不打这个折：要不要纠的门槛不因编辑类型而降（`zhongwne` 原样说得通就不纠成 中文）
        let hints = self.composition.scope_touch_hints();
        let mut best: Option<(f64, f64, f64, Correction)> = None;
        for candidate in candidates {
            // 「删掉刚敲的最后一个字母」不算纠正：用户可能还没敲完，尾巴留着等下一键
            if matches!(candidate.edit, correction::Edit::Delete { index, .. } if index + 1 == scope.len())
            {
                continue;
            }
            // 改完末尾仍是没敲完的声母：原样本来通顺、只欠末键，这种变体只是字频投机，不纠
            if clean_head_with_lone_initial && candidate.segmentation.incomplete_count() > 0 {
                continue;
            }
            // 纠正后的拼音上不再猜第二处敲错：变体本来就是一处编辑之外的读法，再叠一层既慢又几乎不会赢
            let Some(conversion) = self.convert_sentence(&candidate.segmentation.patterns(), false)
            else {
                continue;
            };
            if conversion.has_placeholder() {
                continue;
            }
            let accepted = candidate
                .typo_pair(candidate.corrected.len())
                .map_or(0, |(typed, intended)| {
                    self.learner.typo_count(&typed, &intended)
                });
            let transpose = matches!(candidate.edit, correction::Edit::Transpose { .. });
            let spatial = spatial_edit_cost(&candidate.edit, &candidate.corrected, hints);
            let mut cost = self.typo_costs.correction_cost(transpose, accepted);
            let mut edit_cost = self.typo_costs.correction_cost(false, accepted);
            if let Some(s) = spatial {
                cost = cost.min(s);
                edit_cost = edit_cost.min(s);
            }
            let score = conversion.score - cost;
            let undiscounted = conversion.score - edit_cost;
            if best.as_ref().is_none_or(|(best, _, _, _)| score > *best) {
                let static_score = conversion.static_score - conversion.penalty - edit_cost;
                best = Some((score, undiscounted, static_score, candidate));
            }
        }
        let (_, score, static_score, found) = best?;
        // 噪声信道：只有确实产出可比纠正变体时才算原样整句分，避免纯简拼无变体时白跑一遍整句转换。
        // 原串切不干净（有尾巴）就没有原样得分，任何能转出整句的纠正都胜出
        let raw_score = if tail.is_empty() {
            segmentations
                .first()
                .and_then(|best| self.convert_sentence(&best.patterns(), true))
                .filter(|conversion| !conversion.has_placeholder())
                .map(|conversion| conversion.score)
        } else {
            None
        };
        if raw_score.is_some_and(|raw| score <= raw) {
            tracing::debug!(
                original = %found.original,
                corrected = %found.corrected,
                score,
                raw = raw_score,
                "typed pinyin already reads well, skipping correction"
            );
            return None;
        }
        // 与明确命中的句末英文词（如 `kanyixiacode`、`wodecode`）比分时，键盘上相距较远的非邻键替换
        // （如 `c → w`）物理上极难误触，额外扣分，避免常用词组把句末英文词劫持掉。
        const NON_ADJACENT_SUB_AGAINST_ENGLISH: f64 = 3.0;
        let non_adjacent_sub = match found.edit {
            correction::Edit::Substitute { index, from } => found
                .corrected
                .as_bytes()
                .get(index)
                .map(|&b| char::from(b))
                .is_some_and(|to| !correction::typo::adjacent(from, to)),
            _ => false,
        };
        let comparable_correction = static_score
            - if non_adjacent_sub {
                NON_ADJACENT_SUB_AGAINST_ENGLISH
            } else {
                0.0
            };
        if self
            .mixed_score_against_correction(scope)
            .is_some_and(|mixed| mixed > comparable_correction)
        {
            return None;
        }
        tracing::debug!(
            original = %found.original,
            corrected = %found.corrected,
            score,
            raw = raw_score,
            "spelling correction applied"
        );
        Some(found)
    }

    /// 全拼原样读得通时按落点提示纠正（`eomen` → `women`、`mingyian` → `mingtian`）。
    fn find_pinyin_spatial_edge_correction(
        &self,
        scope: &str,
        segmentations: &[Segmentation],
    ) -> Option<Correction> {
        let (index, from, hint, corrected) =
            self.most_edged_key(scope, correction::typo::adjacent)?;
        let (_, typed) = self.best_complete_reading(segmentations)?;
        let variants = parser::segment(&corrected).ok()?;
        let (segmentation, found) = self.best_complete_reading(&variants)?;
        if segmentation.syllables.len() < 2 || !clearly_better(&typed, &found, hint.cost) {
            return None;
        }
        let static_score = found.static_score - found.penalty - hint.cost;
        if self
            .mixed_score_against_correction(scope)
            .is_some_and(|mixed| mixed > static_score)
        {
            return None;
        }
        Some(Correction {
            original: scope.to_owned(),
            corrected,
            edit: correction::Edit::Substitute { index, from },
            segmentation: segmentation.clone(),
        })
    }

    /// 双拼整段完整时按落点提示纠正。
    fn find_shuangpin_spatial_edge_correction(
        &self,
        scope: &str,
        layout: &Layout,
        orig: &crate::shuangpin::Decoded,
    ) -> Option<Correction> {
        let raw_seg = orig.segmentation()?;
        if raw_seg.syllables.len() < 2 {
            return None;
        }
        let (index, from, hint, corrected) = self.most_edged_key(scope, |from, alt| {
            layout.is_key(alt) && shuangpin_adjacent(from, alt)
        })?;
        let decoded = layout.decode_fuzzy(&corrected, &self.fuzzy);
        if !decoded.is_complete() {
            return None;
        }
        let segmentation = decoded.segmentation()?;
        if segmentation.incomplete_count() > 0 || segmentation.syllables.len() < 2 {
            return None;
        }
        let typed = self.convert_sentence(&raw_seg.patterns(), false)?;
        let found = self.convert_sentence(&segmentation.patterns(), false)?;
        if !clearly_better(&typed, &found, hint.cost) {
            return None;
        }
        Some(Correction {
            original: scope.to_owned(),
            corrected,
            edit: correction::Edit::Substitute { index, from },
            segmentation,
        })
    }

    /// 作用域里最压边的那一键：第几个、敲的是什么、落点提示，以及换掉它之后的整串。
    fn most_edged_key(
        &self,
        scope: &str,
        adjacent: impl Fn(char, char) -> bool,
    ) -> Option<(usize, char, TouchHint, String)> {
        let mut keys: Vec<char> = scope.chars().collect();
        let (index, hint) = self
            .composition
            .scope_touch_hints()
            .iter()
            .enumerate()
            .filter_map(|(index, hint)| Some((index, (*hint)?)))
            .filter(|&(index, hint)| {
                keys.get(index)
                    .is_some_and(|&from| from != hint.alt && adjacent(from, hint.alt))
            })
            .min_by(|a, b| a.1.cost.total_cmp(&b.1.cost))?;
        let from = std::mem::replace(&mut keys[index], hint.alt);
        Some((index, from, hint, keys.into_iter().collect()))
    }

    /// 音节都完整的切法里整句得分最高的一种；带占位音节的不算（`ken'eng` 的 eng 没有字，按 `ke'neng` 读）。
    fn best_complete_reading<'s>(
        &self,
        segmentations: &'s [Segmentation],
    ) -> Option<(&'s Segmentation, Conversion)> {
        segmentations
            .iter()
            .filter(|s| reads_as_typed(s))
            .take(TIED_SEGMENTATIONS)
            .filter_map(|s| Some((s, self.convert_sentence(&s.patterns(), false)?)))
            .filter(|(_, conversion)| !conversion.has_placeholder())
            .max_by(|a, b| a.1.score.total_cmp(&b.1.score))
    }
}

/// `corrected` 扣掉代价后仍比原样高出 [`SPATIAL_EDGE_WIN_MARGIN`]，且两边都没有占位音节。
fn clearly_better(typed: &Conversion, corrected: &Conversion, cost: f64) -> bool {
    !corrected.has_placeholder()
        && !typed.has_placeholder()
        && corrected.text != typed.text
        && corrected.score - cost > typed.score + SPATIAL_EDGE_WIN_MARGIN
}

/// 这处纠正正是落点提示指向的替换时，返回提示的代价。
fn spatial_edit_cost(
    edit: &correction::Edit,
    corrected: &str,
    hints: &[Option<TouchHint>],
) -> Option<f64> {
    let correction::Edit::Substitute { index, .. } = *edit else {
        return None;
    };
    let target = corrected.as_bytes().get(index).copied().map(char::from)?;
    let hint = hints.get(index).copied().flatten()?;
    (hint.alt == target).then_some(hint.cost)
}
