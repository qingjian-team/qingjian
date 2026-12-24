//! 按键串与读音键的小工具：英文直输判断、最长前缀切分、按输入串记选择的键、取前后几个字。

use qingjian_dictionary::SyllablePattern;

use super::aux_code::can_lock_gather_prefix;
use super::mode_keys::ModeKeys;
use super::query::join_spelled;
use super::{Engine, MAX_ENGLISH_WORD_LETTERS, MIN_ENGLISH_WORD_LETTERS};
use crate::fuzzy::FuzzyRules;
use crate::parser::{self, ParseError, Segmentation};
use crate::shuangpin::Layout;

/// 缓冲区是否是英文直输段：含拼音键与 `'` 以外的字符（`no-way`、`a.b`），且不是表达式 / 问字模式。
/// 微软 / 搜狗双拼下 `;` 也是拼音键；双拼直接辅码开启时，合法 4 码后的聚拢键（如 `/`）也不算英文直输。
pub(in crate::engine) fn is_raw(
    text: &str,
    modes: ModeKeys,
    shuangpin: Option<&Layout>,
    zhuyin: bool,
    fuzzy: &FuzzyRules,
    aux_gather_key: Option<char>,
) -> bool {
    let is_key = |c: char| {
        if zhuyin {
            crate::zhuyin::layout::map_key(c).is_some() || c == ' '
        } else {
            match shuangpin {
                Some(scheme) => scheme.is_key(c),
                None => c.is_ascii_lowercase(),
            }
        }
    };
    if text.is_empty() || modes.is_expression(text, zhuyin) || modes.is_question(text, zhuyin) {
        return false;
    }
    for (idx, c) in text.char_indices() {
        if is_key(c) || c == '\'' {
            continue;
        }
        if let (Some(gather), Some(layout)) = (aux_gather_key, shuangpin)
            && c == gather
            && can_lock_gather_prefix(&text[..idx], layout, fuzzy, gather)
        {
            continue;
        }
        return true;
    }
    false
}

/// 原样上屏的字母串像不像一个英文词：纯 ASCII 字母、至少两个。中文模式下还要求它**不能**切成完整的拼音
/// （`hao` 回车多半是要拼音字母本身，`gist` / `python` / `hello` 切不干净才是英文），
/// 且不能长过 [`MAX_ENGLISH_WORD_LETTERS`]；英文模式下敲的全是英文，两条都不用判。
pub(in crate::engine) fn looks_like_english_word(raw: &str, english_mode: bool) -> bool {
    if raw.len() < MIN_ENGLISH_WORD_LETTERS || !raw.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    english_mode
        || (raw.len() <= MAX_ENGLISH_WORD_LETTERS
            && !parser::is_fully_segmentable(&raw.to_ascii_lowercase()))
}

/// 模式的记忆化键：完整音节原样，前缀音节后加 `*`。
pub(in crate::engine) fn pattern_key(pattern: &[SyllablePattern<'_>]) -> String {
    let mut key = String::with_capacity(pattern.len() * 7);
    for p in pattern {
        key.push_str(p.text);
        if !p.complete {
            key.push('*');
        }
        key.push(' ');
    }
    key
}

/// 末尾 `count` 个字符。
pub(in crate::engine) fn take_last_chars(text: &str, count: usize) -> String {
    let total = text.chars().count();
    text.chars().skip(total.saturating_sub(count)).collect()
}

/// 开头 `count` 个字符。
pub(in crate::engine) fn take_first_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// 光标后剩余拼音的显示形式：能切就按音节用 `'` 连上，切不动就原样。
pub(in crate::engine) fn marked_rest(rest: &str, extra: Option<&parser::SyllableTrie>) -> String {
    if rest.is_empty() {
        return String::new();
    }
    match segment_longest_prefix_with_extra(rest, extra) {
        Ok((segmentations, tail)) => join_spelled(&segmentations, tail),
        Err(_) => rest.to_owned(),
    }
}

/// 整段切不动时退而求其次：找能切分的最长前缀，剩余字母作为尾部返回。
/// `kaifv` → (`kai f…` 的切分, `v`)。连第一个字母都切不动才报错。
pub(in crate::engine) fn segment_longest_prefix(
    text: &str,
) -> Result<(Vec<Segmentation>, &str), ParseError> {
    segment_longest_prefix_with_extra(text, None)
}

/// 同 [`segment_longest_prefix`]，附带模糊音补充音节表 `extra`。
pub(in crate::engine) fn segment_longest_prefix_with_extra<'a>(
    text: &'a str,
    extra: Option<&parser::SyllableTrie>,
) -> Result<(Vec<Segmentation>, &'a str), ParseError> {
    match parser::segment_with_extra(text, extra) {
        Ok(segmentations) => Ok((segmentations, "")),
        Err(ParseError::NoSegmentation) => (1..text.len())
            .rev()
            .find_map(|end| {
                parser::segment_with_extra(&text[..end], extra)
                    .ok()
                    .map(|s| (s, &text[end..]))
            })
            .ok_or(ParseError::NoSegmentation),
        Err(error) => Err(error),
    }
}

impl Engine {
    /// 按当前模糊音规则构建补充音节表；无补充音节时返回 `None`。
    pub(in crate::engine) fn build_fuzzy_trie(rules: &FuzzyRules) -> Option<parser::SyllableTrie> {
        let extra = rules.virtual_syllables();
        (!extra.is_empty()).then(|| parser::SyllableTrie::build(&extra))
    }

    /// 按当前模糊音规则切分拼音串。
    pub(in crate::engine) fn segment(&self, text: &str) -> Result<Vec<Segmentation>, ParseError> {
        parser::segment_with_extra(text, self.fuzzy_trie.as_ref())
    }

    /// 按当前模糊音规则切分最长合法前缀，剩余字母作尾部返回。
    pub(in crate::engine) fn segment_longest_prefix<'a>(
        &self,
        text: &'a str,
    ) -> Result<(Vec<Segmentation>, &'a str), ParseError> {
        segment_longest_prefix_with_extra(text, self.fuzzy_trie.as_ref())
    }

    /// 按当前模糊音规则判断 `text` 能否切成每个音节都完整的拼音。
    pub(in crate::engine) fn is_fully_segmentable(&self, text: &str) -> bool {
        parser::is_fully_segmentable_with_extra(text, self.fuzzy_trie.as_ref())
    }

    /// 按输入串查学习记录（`choice_weight` / `recent_picks`）用的键：
    /// 双拼 / 注音在整段解干净时用解码后的全拼（与 `consumed_by` / `whole_scope` 存的一致），
    /// 全拼或解不完的输入照原样去掉 `'`。
    pub(in crate::engine) fn choice_input_key(&self, scope: &str) -> String {
        if let Some(decoded) = self.best_decoded(scope)
            && decoded.tail().is_empty()
            && !decoded.pinyin().is_empty()
        {
            return choice_key(decoded.pinyin(), decoded.pinyin().len());
        }
        choice_key(scope, scope.len())
    }
}

/// 按输入串记选择用的键：作用域开头 `len` 个字节里的字母（去掉分隔符 `'`），
/// 查询时按候选覆盖的字母数截取同一个串，两边才对得上。
pub(in crate::engine) fn choice_key(scope: &str, len: usize) -> String {
    scope[..len.min(scope.len())]
        .chars()
        .filter(|c| *c != '\'')
        .collect()
}

/// 这种切分每个音节都完整：敲的拼音照原样就读得通。这时首选只按原样读，拼写纠错的读法只当备选。
pub(in crate::engine) fn reads_as_typed(segmentation: &Segmentation) -> bool {
    segmentation.incomplete_count() == 0
}

/// 这串音节逐个对得上敲的音节：数目相同、每个都是敲的那个（没打完的以它开头），没经过敲错边。
pub(in crate::engine) fn matches_patterns(
    syllables: &[String],
    patterns: &[SyllablePattern<'_>],
) -> bool {
    syllables.len() == patterns.len()
        && syllables
            .iter()
            .zip(patterns)
            .all(|(syllable, pattern)| pattern.accepts(syllable))
}

/// 切分里非末尾的简拼音节数，见 `ranking::Scored::abbreviated`。
pub(in crate::engine) fn abbreviated_count(patterns: &[SyllablePattern<'_>]) -> usize {
    patterns
        .iter()
        .rev()
        .skip(1)
        .filter(|p| !p.complete)
        .count()
}

/// 候选读音的学习键：音节无分隔符连起来（`kai fa` → `kaifa`）。
/// 按输入串记选择时与字面键各记一份，换个打法也认账（见 [`crate::Learner::record_choice`]）。
pub(in crate::engine) fn reading_key<'a>(syllables: impl IntoIterator<Item = &'a str>) -> String {
    syllables.into_iter().collect()
}

/// 光标后的第一个「单位」占几个字节：先跳过紧跟的 `'`，再算一个音节；规则同 [`unit_len_before`]。
pub(in crate::engine) fn unit_len_after(
    after: &str,
    shuangpin: bool,
    plain: bool,
    extra: Option<&parser::SyllableTrie>,
) -> usize {
    let trimmed = after.trim_start_matches('\'');
    let separators = after.len() - trimmed.len();
    let Some(first) = trimmed.chars().next() else {
        return separators;
    };
    if plain || !first.is_ascii_lowercase() {
        let run = if first.is_ascii_alphanumeric() {
            trimmed
                .chars()
                .take_while(char::is_ascii_alphanumeric)
                .map(char::len_utf8)
                .sum()
        } else {
            first.len_utf8()
        };
        return separators + run;
    }
    if shuangpin {
        let run = trimmed
            .chars()
            .take_while(|c| c.is_ascii_lowercase() || *c == ';')
            .count();
        return separators + run.min(2);
    }
    let syllable = match segment_longest_prefix_with_extra(trimmed, extra) {
        Ok((segmentations, _)) => segmentations
            .first()
            .and_then(|s| s.syllables.first())
            .map_or(1, |s| s.text.len()),
        Err(_) => 1,
    };
    separators + syllable
}

/// 光标前的最后一个「单位」占几个字节：拼音里是一个音节（连同它后面的 `'`），见 [`Engine::delete_syllable_backward`]。
pub(in crate::engine) fn unit_len_before(
    before: &str,
    shuangpin: bool,
    plain: bool,
    extra: Option<&parser::SyllableTrie>,
) -> usize {
    let trimmed = before.trim_end_matches('\'');
    let separators = before.len() - trimmed.len();
    let Some(last) = trimmed.chars().last() else {
        return separators;
    };
    // 直输段 / 表达式 / 问字，或末尾不是字母：字母数字连成一段删，其他字符一次一个
    if plain || !last.is_ascii_lowercase() {
        let run = if last.is_ascii_alphanumeric() {
            trimmed
                .chars()
                .rev()
                .take_while(char::is_ascii_alphanumeric)
                .map(char::len_utf8)
                .sum()
        } else {
            last.len_utf8()
        };
        return separators + run;
    }
    if shuangpin {
        // 两键一音节：连着的键数是奇数说明末尾落单一键
        let run = trimmed
            .chars()
            .rev()
            .take_while(|c| c.is_ascii_lowercase() || *c == ';')
            .count();
        return separators + if run % 2 == 1 { 1 } else { 2 };
    }
    let syllable = match segment_longest_prefix_with_extra(trimmed, extra) {
        Ok((_, tail)) if !tail.is_empty() => tail.len(),
        Ok((segmentations, _)) => segmentations
            .first()
            .and_then(|s| s.syllables.last())
            .map_or(1, |s| s.text.len()),
        Err(_) => 1,
    };
    separators + syllable
}
