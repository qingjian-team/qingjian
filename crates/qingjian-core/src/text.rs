//! 按字符类别找文字边界的几把尺子。
//!
//! 壳里的「删一个词」「横向滑一格挪一个字」这类手势要用它，各平台共用一个实现，
//! 免得到安卓、iOS、鸿蒙上各写一份、边界规则还各不相同。

/// 是不是汉字（含扩展区与兼容区）。
///
/// 安卓壳里「中文逐字」开关按它分流：汉字的删法与英文词不同，
/// 规则放在这里，各平台共用一份，别在壳里各写一遍。
pub fn is_han(c: char) -> bool {
    let code = c as u32;
    (0x3400..=0x4DBF).contains(&code)
        || (0x4E00..=0x9FFF).contains(&code)
        || (0xF900..=0xFAFF).contains(&code)
}

/// 光标前那个「词」有多长（`before` 末尾往回数，按 **UTF-16 单位** 计），删一词手势按它定边界。
///
/// 拉丁字母、数字、下划线、连字符、撇号连成一串算一个词（`hello_world`、`version-2`、`it's`
/// 都是整串），汉字、假名、标点一个字符算一个；`before` 以空白结尾时先吃掉那一段连续的空白。
///
/// 按 UTF-16 单位而不是 Unicode 字符计，与 [`line_tail_length`] 和安卓的 `deleteSurroundingText`
/// 同一套：BMP 之外的字符（emoji、扩展 B 的汉字）占两个单位。壳拿这个长度去截字符串、删文字，
/// 单位对上了才不会切在代理对中间、删出半个字符。
///
/// 只看字符类别、不看词库：正文已经上屏，结果不该因为学了新词而变。
///
/// ```
/// use qingjian_core::text::word_tail_length;
///
/// assert_eq!(word_tail_length("hello_world"), 11);
/// assert_eq!(word_tail_length("hello world"), 5);
/// assert_eq!(word_tail_length("你好世界"), 1);
/// assert_eq!(word_tail_length("abc   "), 3);
/// assert_eq!(word_tail_length("😀"), 2);
/// assert_eq!(word_tail_length(""), 0);
/// ```
pub fn word_tail_length(before: &str) -> usize {
    let Some(last) = before.chars().next_back() else {
        return 0;
    };
    if last.is_whitespace() {
        return before
            .chars()
            .rev()
            .take_while(|c| c.is_whitespace())
            .map(|c| c.len_utf16())
            .sum();
    }
    if !is_word_char(last) {
        return last.len_utf16();
    }
    before
        .chars()
        .rev()
        .take_while(|c| is_word_char(*c))
        .map(|c| c.len_utf16())
        .sum()
}

/// 算不算「一个词里的字符」：拉丁字母、数字、下划线、连字符与撇号。
///
/// 壳里的删除手势据此判断「按下删除键那一下是不是已经删掉了一整个『一段』」。
///
/// 汉字、假名、全角标点、空白都不算 —— 那些一个字符就是一段。
pub fn is_word_char(c: char) -> bool {
    if c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '\'' {
        return true;
    }
    // 带音标的拉丁字母（café、naïve）在拉丁扩展与拉丁扩展补充里；中间夹着的 × ÷ 不是字母
    (0xC0..=0x24F).contains(&(c as u32)) && c != '×' && c != '÷'
}

#[cfg(test)]
mod tests {
    use super::word_tail_length;

    /// 一行一个用例：按下时的正文、该删掉几个 UTF-16 单位、说明。
    const CASES: &[(&str, usize, &str)] = &[
        ("hello_world", 11, "拉丁与下划线连成一串"),
        ("hello world", 5, "空格断开"),
        ("hello wor", 3, "没打完的词也是整串"),
        ("你好世界", 1, "汉字一个字符算一个"),
        ("你好，世界", 1, "标点不断开汉字"),
        ("abc   ", 3, "结尾空白整段吃掉"),
        ("café", 4, "带音标的拉丁字母算在词里"),
        ("version-2", 9, "连字符算在词里"),
        ("it's", 4, "撇号算在词里"),
        ("3.14", 2, "点不断开数字，只删最后一段"),
        ("a", 1, "只剩一个字"),
        (" ", 1, "只有空白"),
        ("😀", 2, "BMP 外的字符占两个 UTF-16 单位"),
        ("a😀", 2, "emoji 前面是字母也不并进这一串"),
        ("", 0, "空串"),
    ];

    #[test]
    fn the_tail_is_measured_by_character_class() {
        for (before, want, note) in CASES {
            assert_eq!(word_tail_length(before), *want, "{before:?}：{note}");
        }
    }

    #[test]
    fn a_whole_word_covers_the_whole_string() {
        assert_eq!(word_tail_length("hello_world"), "hello_world".len());
    }

    /// 长度落在字符边界上：壳按它截字符串，截出来的尾巴一直是完整的字符。
    #[test]
    fn the_tail_is_made_of_whole_characters() {
        for s in [
            "hello_world",
            "你好世界",
            "😀😀",
            "a😀",
            "abc   ",
            "かわいい",
            "it's",
        ] {
            let length = word_tail_length(s);
            let units: Vec<u16> = s.encode_utf16().collect();
            assert!(length <= units.len(), "{s:?} -> {length}");
            let tail = String::from_utf16(&units[units.len() - length..]);
            assert!(tail.is_ok(), "{s:?} -> {length} 切在代理对中间");
        }
    }
}

/// 「删整行」要从光标前往回删掉多少字符（按 UTF-16 计，与 Android 的 `deleteSurroundingText` 一致）。
///
/// 规则：删光标前那一段的最后一行；光标恰在行首（也就是紧挨着换行）时，连上一行的换行一起删，
/// 不留空行。放在这里而不是壳里，理由与 [`word_tail_length`] 一样：整行边界只有一份。
pub fn line_tail_length(before: &str) -> usize {
    if before.is_empty() {
        return 0;
    }
    let trimmed = before.trim_end_matches('\n');
    let start = trimmed.rfind('\n').map_or(0, |i| i + 1);
    before[start..].encode_utf16().count()
}

#[cfg(test)]
mod line_tail_tests {
    use super::line_tail_length;

    /// 删最后一行。
    #[test]
    fn deletes_the_last_line_only() {
        assert_eq!(line_tail_length("line1\nline2\nline3\nline4"), 5);
        assert_eq!(line_tail_length("abc"), 3);
    }

    /// 光标在行首时连上一行的换行一起删。
    #[test]
    fn at_line_start_it_takes_the_previous_line_with_its_newline() {
        assert_eq!(line_tail_length("line1\nline2\n"), 6);
        assert_eq!(line_tail_length("abc\n"), 4);
        assert_eq!(line_tail_length("\n"), 1);
    }

    /// 空输入不删；汉字按 UTF-16 计（BMP 内与字符数相同）。
    #[test]
    fn empty_and_wide_characters() {
        assert_eq!(line_tail_length(""), 0);
        assert_eq!(line_tail_length("第一行\n第二行"), 3);
    }

    /// 长度永远不超过输入。
    #[test]
    fn length_never_exceeds_the_input() {
        for s in ["a", "a\n", "a\nb", "a\nb\n", "\nabc", "abc\n\n"] {
            let n = line_tail_length(s);
            assert!(n <= s.encode_utf16().count(), "{s:?} -> {n}");
        }
    }
}
