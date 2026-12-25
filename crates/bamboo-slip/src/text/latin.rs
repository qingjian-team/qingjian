//! 把一段文字按「拉丁字母与数字」和别的字切开，两边各用各的字体。

use std::ops::Range;

/// 连续同类的片段（字节区间，是否拉丁）；空格跟着前面的片段，开头的空格跟着后面的。
pub(super) fn runs(text: &str) -> Vec<(Range<usize>, bool)> {
    let mut runs: Vec<(Range<usize>, bool)> = Vec::new();
    let mut leading = 0;
    for (start, ch) in text.char_indices() {
        let end = start + ch.len_utf8();
        if ch == ' ' {
            match runs.last_mut() {
                Some((range, _)) => range.end = end,
                None => leading = end,
            }
            continue;
        }
        let latin = is_latin(ch) || ch == '·' && !beside_other_script(text, start, end);
        match runs.last_mut() {
            Some((range, kind)) if *kind == latin || is_combining(ch) => range.end = end,
            Some(_) => runs.push((start..end, latin)),
            None => runs.push((start - leading..end, latin)),
        }
    }
    if runs.is_empty() && !text.is_empty() {
        runs.push((0..text.len(), false));
    }
    runs
}

/// `text[start..end]` 前后最近的字（跳过空格）里有不是拉丁的：外国人名「约翰·史密斯」的间隔点跟汉字，
/// 两个英文译词之间的、单独成段的用拉丁那个，中文字体里它占一整格。
fn beside_other_script(text: &str, start: usize, end: usize) -> bool {
    let before = text[..start].chars().rev().find(|ch| *ch != ' ');
    let after = text[end..].chars().find(|ch| *ch != ' ');
    before.into_iter().chain(after).any(|ch| !is_latin(ch))
}

/// ASCII 的字母、数字与标点，带附加符号的拉丁字母，国际音标。
fn is_latin(ch: char) -> bool {
    ch.is_ascii_graphic()
        || matches!(ch, '\u{00C0}'..='\u{02FF}' | '\u{1D00}'..='\u{1DBF}' | '\u{1E00}'..='\u{1EFF}')
            && !matches!(ch, '×' | '÷')
        || is_combining(ch)
}

/// 组合用附加符号，永远与前一个字母同一个字体。
fn is_combining(ch: char) -> bool {
    matches!(ch, '\u{0300}'..='\u{036F}')
}

#[cfg(test)]
mod tests {
    use super::runs;

    fn split(text: &str) -> Vec<(&str, bool)> {
        runs(text)
            .into_iter()
            .map(|(range, latin)| (&text[range], latin))
            .collect()
    }

    #[test]
    fn latin_letters_and_digits_split_from_han() {
        assert_eq!(
            split("用 iPhone 16 拍照"),
            [("用 ", false), ("iPhone 16 ", true), ("拍照", false)]
        );
        assert_eq!(split("hello · hi"), [("hello · hi", true)]);
        assert_eq!(split(" · "), [(" · ", true)]);
        assert_eq!(split("约翰·史密斯"), [("约翰·史密斯", false)]);
        assert_eq!(split("café Tiếng"), [("café Tiếng", true)]);
        assert_eq!(
            split("e\u{0301}，a"),
            [("e\u{0301}", true), ("，", false), ("a", true)]
        );
    }

    /// 字族表里另给了拉丁字族时，英文与数字用它、汉字照旧，带颜色片段的文字也一样；没装的字族当没给。
    #[cfg(target_os = "macos")]
    #[test]
    fn latin_family_is_used_for_latin_only() {
        use std::path::PathBuf;
        use std::sync::Arc;

        use crate::color::Color;
        use crate::fonts::FontLibrary;
        use crate::text::font::{FamilyChain, FamilyList, FamilyTable, FontSpec};
        use crate::text::{TextPainter, TextStyle};

        let mut painter = TextPainter::new(FontLibrary::system("zh-CN").unwrap());
        painter.load_fonts(&[PathBuf::from(
            "/System/Library/Fonts/Supplemental/Georgia.ttf",
        )]);
        let style = TextStyle::new(FontSpec::new(24.0, 30.0), 12.0, Color::rgb(0, 0, 0), 1.0);
        let mut families = |latin: &str| {
            let table = FamilyTable::new(FamilyChain {
                main: FamilyList::system(),
                latin: Some(FamilyList(vec![latin.to_owned()])),
            });
            painter.use_families(&Arc::new(table));
            let traced = painter.trace_families("你好 abc 12", &style);
            let width = painter.measure("你好 abc 12", &style).width;
            let red = Color::rgb(200, 0, 0);
            let mut canvas = crate::Canvas::new(300, 40).unwrap();
            let spans = [(0..3, red), (3..13, style.color)];
            let drawn =
                painter.draw_colored(&mut canvas, "你好 abc 12", &style, (0.0, 0.0), None, &spans);
            assert!((drawn - width).abs() < 0.01, "{drawn} {width}");
            traced
        };
        let georgia = families("Georgia");
        assert_eq!(georgia.last().map(String::as_str), Some("Georgia"));
        assert_ne!(georgia[0], "Georgia");
        assert!(!families("No Such Font").contains(&"Georgia".to_owned()));
    }

    /// 片段首尾相接、盖住整段，整形时一个字节都不能丢。
    #[test]
    fn runs_cover_the_whole_text() {
        for text in ["", " ", "  你好 a", " a你", "👋hi", "int. · 你×2"] {
            let mut at = 0;
            for (range, _) in runs(text) {
                assert_eq!(range.start, at, "{text}");
                at = range.end;
            }
            assert_eq!(at, text.len(), "{text}");
        }
    }
}
