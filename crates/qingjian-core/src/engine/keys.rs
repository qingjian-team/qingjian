//! 按键串与读音键的小工具：英文直输判断、最长前缀切分、按输入串记选择的键、取前后几个字。

use qingjian_dictionary::SyllablePattern;

use super::aux_code::can_lock_gather_prefix;
use super::mode_keys::ModeKeys;
use super::query::join_spelled;
use super::{MAX_ENGLISH_WORD_LETTERS, MIN_ENGLISH_WORD_LETTERS};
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
pub(in crate::engine) fn marked_rest(rest: &str) -> String {
    if rest.is_empty() {
        return String::new();
    }
    match segment_longest_prefix(rest) {
        Ok((segmentations, tail)) => join_spelled(&segmentations, tail),
        Err(_) => rest.to_owned(),
    }
}

/// 整段切不动时退而求其次：找能切分的最长前缀，剩余字母作为尾部返回。
/// `kaifv` → (`kai f…` 的切分, `v`)。连第一个字母都切不动才报错。
pub(in crate::engine) fn segment_longest_prefix(
    text: &str,
) -> Result<(Vec<Segmentation>, &str), ParseError> {
    match parser::segment(text) {
        Ok(segmentations) => Ok((segmentations, "")),
        Err(ParseError::NoSegmentation) => (1..text.len())
            .rev()
            .find_map(|end| {
                parser::segment(&text[..end])
                    .ok()
                    .map(|s| (s, &text[end..]))
            })
            .ok_or(ParseError::NoSegmentation),
        Err(error) => Err(error),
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
