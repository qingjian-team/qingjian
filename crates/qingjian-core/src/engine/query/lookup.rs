//! 词级查找：每个位置展开成多种写法，再按这些写法查主词库与用户词。

use qingjian_dictionary::Match;

use crate::correction::typo;
use crate::engine::Learner;
use crate::fuzzy::Expanded;
use crate::touch_hint::TouchHint;
use crate::{Engine, Segmentation, correction, sentence};

/// 双拼单键物理邻键替换的词图边代价（nat）：两键同时承载声母与韵母，每音节合法邻键变体约 8–12 个，
/// 需高于全拼（3.5 nat）以避免高频虚词误改干净整句，同时仍低于真实误触导致的语义断层代价。
const SHUANGPIN_TYPO_SUBSTITUTE_COST: f64 = 5.0;

/// 双拼音节内两键换位的词图边代价（nat）：互换会同时改变声母与韵母（如小鹤 `ug` sheng ↔ `gu` gu），
/// 不像全拼字母换位那样局部保音，需显著高于全拼（2.0 nat）。
const SHUANGPIN_TYPO_TRANSPOSE_COST: f64 = 4.5;

/// 候选列表的一次词库查询最多带回多少条「更长词」命中（精确词全留）。
/// 候选最终只排前几百条；大词库上单字母之类的前缀能命中上百万条，
/// 只对前缀扩展（更长词）设上限，取词频最高的一批。整句词图不走这里，不受影响。
pub(in crate::engine) const CANDIDATE_LOOKUP_CAP: usize = 2_000;

impl Engine {
    /// 每个位置的写法：敲的原样、模糊音，再加音节级敲错变体当带代价的边。
    /// 全拼按 `correction::typo` 展开并按个人敲错表打折；双拼按当前键位表做音节内两键换位与物理邻键替换
    /// （至少 2 个音节才加，原样读得通时由 `converting` 仅在弱位按需展开并保住原样首位，读不通时救回手滑误触如 `njhc → 你好`）。
    /// 太短的输入、非末尾带简拼的切分、不完整位置不加敲错变体。
    pub(in crate::engine) fn expand_positions(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
        typos: bool,
    ) -> Expanded {
        self.expand_positions_masked(patterns, typos, None)
    }

    /// 同 [`Self::expand_positions`]，`typo_mask` 为 `Some(mask)` 时双拼仅在 `mask[index]` 为真的位置展开邻键变体，
    /// 避免在干净长句的流畅多字词上做全组合展开拖慢查词或引入噪声。
    pub(in crate::engine) fn expand_positions_masked(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
        typos: bool,
        typo_mask: Option<&[bool]>,
    ) -> Expanded {
        let mut expanded = self.fuzzy.expand(patterns);
        if !typos || !self.spelling_correction {
            return expanded;
        }
        // 非末尾有简拼 / 残缺音节的切分（`kai f a`）本来就不是用户敲的原话，不在它上面再猜敲错
        let inner_abbreviated = patterns
            .iter()
            .take(patterns.len().saturating_sub(1))
            .any(|p| !p.complete);
        if inner_abbreviated {
            return expanded;
        }
        let hints = self.composition.scope_touch_hints();
        let has_hints = self.composition.has_touch_hints();
        if let Some(layout) = self.shuangpin.as_deref() {
            if patterns.len() < 2 {
                return expanded;
            }
            // 优先对齐当前缓冲区的双拼解码单元拿到实际敲的 2 键（兼容零声母多写法与一键多韵），对不上再按主编码反查
            let typed_pairs = self.shuangpin_typed_pairs(patterns);
            let pair_hints = if has_hints {
                self.shuangpin_pair_touch_hints(patterns, hints)
            } else {
                None
            };
            for (index, pattern) in patterns.iter().enumerate() {
                if !pattern.complete
                    || typo_mask.is_some_and(|mask| !mask.get(index).copied().unwrap_or(false))
                {
                    continue;
                }
                let pair = typed_pairs
                    .as_ref()
                    .and_then(|pairs| pairs.get(index).copied().flatten())
                    .or_else(|| layout.encode(pattern.text));
                let Some([first, second]) = pair else {
                    continue;
                };
                let [h0, h1] = pair_hints
                    .as_ref()
                    .and_then(|list| list.get(index).copied())
                    .unwrap_or([None, None]);
                for (text, kind) in layout.typo_variants(first, second, pattern.text) {
                    let mut cost = match kind {
                        correction::TypoKind::Transpose => SHUANGPIN_TYPO_TRANSPOSE_COST,
                        _ => SHUANGPIN_TYPO_SUBSTITUTE_COST,
                    };
                    if kind == correction::TypoKind::Substitute {
                        if let Some(hint) = h0
                            && layout
                                .syllables(hint.alt, second)
                                .iter()
                                .any(|s| s == &text)
                        {
                            cost = cost.min(hint.cost);
                        }
                        if let Some(hint) = h1
                            && layout.syllables(first, hint.alt).iter().any(|s| s == &text)
                        {
                            cost = cost.min(hint.cost);
                        }
                    }
                    expanded.push_alternative(index, &text, cost);
                }
            }
            return expanded;
        }
        let letters: usize = patterns.iter().map(|p| p.text.len()).sum();
        let starts = if has_hints {
            self.pinyin_pattern_starts(patterns)
        } else {
            None
        };
        if letters < correction::MIN_LETTERS {
            // 太短的输入只补落点提示指向的那个音节
            if let Some(starts) = starts {
                for (index, pattern) in patterns.iter().enumerate() {
                    if !pattern.complete {
                        continue;
                    }
                    let start = starts[index];
                    for (text, kind) in typo::variants(pattern.text) {
                        if *kind == correction::TypoKind::Substitute
                            && let Some(cost) =
                                spatial_substitute_cost(pattern.text, text, start, hints)
                        {
                            expanded.push_alternative(index, text, cost);
                        }
                    }
                }
            }
            return expanded;
        }
        for (index, pattern) in patterns.iter().enumerate() {
            if !pattern.complete {
                continue;
            }
            let start = starts.as_ref().and_then(|s| s.get(index).copied());
            for (text, kind) in typo::variants(pattern.text) {
                let accepted = self.learner.typo_count(pattern.text, text);
                let mut cost = self.typo_costs.typo_cost(*kind, accepted);
                if *kind == correction::TypoKind::Substitute
                    && let Some(start) = start
                    && let Some(spatial_cost) =
                        spatial_substitute_cost(pattern.text, text, start, hints)
                {
                    cost = cost.min(spatial_cost);
                }
                expanded.push_alternative(index, text, cost);
            }
        }
        expanded
    }

    /// 单音节全拼按落点提示补上邻键那个音节，返回补了哪些（末音节算不算打完要用）。
    pub(in crate::engine) fn append_spatial_single_syllable(
        &self,
        expanded: &mut Expanded,
        syllable: &str,
    ) -> Vec<String> {
        let hints = self.composition.scope_touch_hints();
        if self.composition.scope() != syllable {
            return Vec::new();
        }
        let mut added = Vec::new();
        for (text, kind) in typo::variants(syllable) {
            if *kind == correction::TypoKind::Substitute
                && let Some(cost) = spatial_substitute_cost(syllable, text, 0, hints)
                && expanded.push_complete_alternative(0, text, cost)
            {
                added.push((*text).to_owned());
            }
        }
        added
    }

    /// 各全拼音节在作用域里从第几个字符开始（跳过 `'`），对不上为空。
    fn pinyin_pattern_starts(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
    ) -> Option<Vec<usize>> {
        let scope = self.composition.scope();
        let bytes = scope.as_bytes();
        let mut cursor = 0usize;
        let mut starts = Vec::with_capacity(patterns.len());
        for pattern in patterns {
            while cursor < bytes.len() && bytes[cursor] == b'\'' {
                cursor += 1;
            }
            if !scope[cursor..].starts_with(pattern.text) {
                return None;
            }
            starts.push(cursor);
            cursor += pattern.text.len();
        }
        Some(starts)
    }

    /// 各双拼音节两个键的落点提示，对不上为空。
    fn shuangpin_pair_touch_hints(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
        hints: &[Option<TouchHint>],
    ) -> Option<Vec<[Option<TouchHint>; 2]>> {
        let layout = self.shuangpin.as_deref()?;
        let scope = self.composition.scope();
        let decoded = layout.decode_fuzzy(scope, &self.fuzzy);
        let units: Vec<_> = decoded
            .units()
            .iter()
            .filter(|u| !u.is_separator())
            .collect();
        if units.len() < patterns.len() {
            return None;
        }
        let bytes = scope.as_bytes();
        let mut cursor = 0usize;
        let mut out = Vec::with_capacity(patterns.len());
        for (unit, pattern) in units.iter().zip(patterns) {
            while cursor < bytes.len() && bytes[cursor] == b'\'' {
                cursor += 1;
            }
            if unit.pinyin != pattern.text || !scope[cursor..].starts_with(&unit.keys) {
                return None;
            }
            let pair = if unit.complete && unit.keys.len() == 2 {
                [
                    hints.get(cursor).copied().flatten(),
                    hints.get(cursor + 1).copied().flatten(),
                ]
            } else {
                [None, None]
            };
            out.push(pair);
            cursor += unit.keys.len();
        }
        Some(out)
    }

    /// 若 `patterns` 与当前作用域的双拼解码单元逐音节对齐，返回每个位置实际敲下的两键（非完整双拼单元为 `None`）。
    fn shuangpin_typed_pairs(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
    ) -> Option<Vec<Option<[char; 2]>>> {
        let layout = self.shuangpin.as_deref()?;
        let decoded = layout.decode_fuzzy(self.composition.scope(), &self.fuzzy);
        let units: Vec<_> = decoded
            .units()
            .iter()
            .filter(|u| !u.is_separator())
            .collect();
        if units.len() < patterns.len() {
            return None;
        }
        let mut pairs = Vec::with_capacity(patterns.len());
        for (unit, pattern) in units.iter().zip(patterns) {
            if unit.pinyin != pattern.text {
                return None;
            }
            let mut chars = unit.keys.chars();
            let pair = if unit.complete {
                match (chars.next(), chars.next(), chars.next()) {
                    (Some(a), Some(b), None) => Some([a, b]),
                    _ => None,
                }
            } else {
                None
            };
            pairs.push(pair);
        }
        Some(pairs)
    }

    /// 本地整句转换把最优切分转成的汉字，给云端当参考（问字模式里就是问题的汉字形式）；转不出或有占位音节为空。
    pub(in crate::engine) fn local_guess(&self, segmentations: &[Segmentation]) -> String {
        segmentations
            .first()
            .and_then(|best| self.convert_sentence(&best.patterns(), true))
            .filter(|conversion| !conversion.has_placeholder())
            .map(|conversion| conversion.text)
            .unwrap_or_default()
    }

    /// 词级排序里一个候选的上下文得分：语言模型（不认识就按词频兜底）与个人 n-gram 插值，再乘读音占比。
    pub(in crate::engine) fn word_log_prob(&self, hit: &Match<'_>, log_total: f64) -> f64 {
        sentence::transition_log_prob(
            &*self.language_model,
            self.personal(),
            self.chain.context(),
            hit.text,
            sentence::fallback_log_prob(hit.text, hit.frequency, hit.secondary, log_total),
        ) - sentence::reading_cost(hit)
    }

    /// [`Self::lookup_all`] 的流式版本：逐条回调词库命中，省去单字母/大简拼查询分配数万条 `Match` 的瞬时大堆。
    pub(in crate::engine) fn visit_all<'a>(
        &'a self,
        positions: &[Vec<qingjian_dictionary::SyllablePattern<'_>>],
        mut emit: impl FnMut(Match<'a>),
    ) {
        self.dictionary.visit_pattern_alt(positions, &mut emit);
        for dictionary in self.all_dictionaries().into_iter().skip(1) {
            if dictionary.is_secondary() {
                dictionary.visit_exact_alt(positions, &mut emit);
            } else {
                dictionary.visit_pattern_alt(positions, &mut emit);
            }
        }
    }

    /// [`Self::visit_all`] 的有界版：精确命中全留，更长的前缀词每次最多回调 `cap` 条
    /// （`cap == 0` 表示只要精确命中）。只给候选列表用；整句词图仍走无界的查词。
    pub(in crate::engine) fn visit_all_with_cap<'a>(
        &'a self,
        positions: &[Vec<qingjian_dictionary::SyllablePattern<'_>>],
        cap: usize,
        mut emit: impl FnMut(Match<'a>),
    ) {
        self.dictionary
            .visit_pattern_alt_capped(positions, cap, &mut emit);
        for dictionary in self.all_dictionaries().into_iter().skip(1) {
            if dictionary.is_secondary() {
                dictionary.visit_exact_alt(positions, &mut emit);
            } else {
                dictionary.visit_pattern_alt_capped(positions, cap, &mut emit);
            }
        }
    }

    /// 主词库与用户词一起查（每个位置多种写法）。用户词是用户自己选过的（云联想接受的词等），排序上靠 weight 自然靠前。
    /// 补充词库只要音节数正好对上的：它的长词当前缀补全会占满第一页（`anzhao` 全是 按照规定 / 按照相关）。
    pub(in crate::engine) fn lookup_all(
        &self,
        positions: &[Vec<qingjian_dictionary::SyllablePattern<'_>>],
    ) -> Vec<Match<'_>> {
        let mut hits = self.dictionary.lookup_pattern_alt(positions);
        for dictionary in self.all_dictionaries().into_iter().skip(1) {
            if dictionary.is_secondary() {
                hits.extend(dictionary.lookup_exact_alt(positions));
            } else {
                hits.extend(dictionary.lookup_pattern_alt(positions));
            }
        }
        hits
    }

    /// `text` 按这串音节在补充词库以外的词库里（主词库、附加词库、用户词）。
    pub(in crate::engine) fn in_primary_dictionary(
        &self,
        text: &str,
        syllables: &[String],
    ) -> bool {
        let patterns: Vec<_> = syllables
            .iter()
            .map(|s| qingjian_dictionary::SyllablePattern::complete(s))
            .collect();
        self.all_dictionaries()
            .into_iter()
            .filter(|d| !d.is_secondary())
            .any(|d| d.lookup_exact(&patterns).iter().any(|m| m.text == text))
    }

    /// `text` 按这串音节是否在非用户词的主/附加词库里（不含 `user_words` 自造词与补充词库）。
    pub(in crate::engine) fn in_non_user_primary_dictionary(
        &self,
        text: &str,
        syllables: &[String],
    ) -> bool {
        let patterns: Vec<_> = syllables
            .iter()
            .map(|s| qingjian_dictionary::SyllablePattern::complete(s))
            .collect();
        std::iter::once(&self.dictionary)
            .chain(self.extra_dictionaries.iter())
            .filter(|d| !d.is_secondary())
            .any(|d| d.lookup_exact(&patterns).iter().any(|m| m.text == text))
    }

    /// 只要音节数正好等于位置数的词，主词库与用户词一起查（流式版本，避免前缀大查词分配临时大 `Vec`）。
    pub(in crate::engine) fn visit_exact_all<'a>(
        &'a self,
        positions: &[Vec<qingjian_dictionary::SyllablePattern<'_>>],
        mut emit: impl FnMut(Match<'a>),
    ) {
        self.dictionary.visit_exact_alt(positions, &mut emit);
        for dictionary in self.all_dictionaries().into_iter().skip(1) {
            dictionary.visit_exact_alt(positions, &mut emit);
        }
    }

    /// 只要音节数正好等于位置数的词，主词库与用户词一起查。
    pub(in crate::engine) fn lookup_exact_all(
        &self,
        positions: &[Vec<qingjian_dictionary::SyllablePattern<'_>>],
    ) -> Vec<Match<'_>> {
        let mut hits = self.dictionary.lookup_exact_alt(positions);
        for dictionary in self.all_dictionaries().into_iter().skip(1) {
            hits.extend(dictionary.lookup_exact_alt(positions));
        }
        hits
    }

    /// 流式遍历精确命中（音节数等于位置数）并返回任意词库是否存在以这串位置为前缀的更长词，
    /// 避免九宫格前缀查词一次性分配大块临时 `Vec<Match>`。
    pub(in crate::engine) fn visit_exact_all_step<'a>(
        &'a self,
        positions: &[Vec<qingjian_dictionary::SyllablePattern<'_>>],
        mut emit: impl FnMut(Match<'a>),
    ) -> bool {
        let mut has_longer = self.dictionary.visit_exact_alt_step(positions, &mut emit);
        for dictionary in self.all_dictionaries().into_iter().skip(1) {
            has_longer |= dictionary.visit_exact_alt_step(positions, &mut emit);
        }
        has_longer
    }
}

/// `intended` 与 `typed` 只差一个字母、且正是那一键的落点提示时，返回提示的代价；`start` 是音节在作用域里的起点。
fn spatial_substitute_cost(
    typed: &str,
    intended: &str,
    start: usize,
    hints: &[Option<TouchHint>],
) -> Option<f64> {
    let a = typed.as_bytes();
    let b = intended.as_bytes();
    if a.len() != b.len() {
        return None;
    }
    let mut diff: Option<(usize, char)> = None;
    for i in 0..a.len() {
        if a[i] != b[i] {
            if diff.is_some() {
                return None;
            }
            diff = Some((i, char::from(b[i])));
        }
    }
    let (offset, target_ch) = diff?;
    let hint = hints.get(start + offset).copied().flatten()?;
    (hint.alt == target_ch).then_some(hint.cost)
}
