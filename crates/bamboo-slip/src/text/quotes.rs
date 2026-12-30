//! 弯引号 `“”‘’` 中西文共用码位，中文里要用汉字字体的字形：西文界面字体可能把它画成斜的两撇，看着像 `〝〞`。

use std::ops::Range;

use unicode_script::{Script, UnicodeScript};

/// 该用汉字字体画的引号（字节区间，相邻的合并）。整段有中日文字或全角标点、或没有任何字母数字时算，
/// 这样 `他说“OK”` 的一对引号是同一个字体；夹在两个西文字母之间的是撇号（`don’t`），不算。
pub(super) fn han_quotes(text: &str) -> Vec<Range<usize>> {
    let mut ranges: Vec<Range<usize>> = Vec::new();
    if !text.contains(is_quote)
        || !text.contains(is_east_asian) && text.contains(char::is_alphanumeric)
    {
        return ranges;
    }
    for (start, ch) in text.char_indices() {
        let end = start + ch.len_utf8();
        if !is_quote(ch) || ch == '’' && is_apostrophe(text, start, end) {
            continue;
        }
        match ranges.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ => ranges.push(start..end),
        }
    }
    ranges
}

fn is_quote(ch: char) -> bool {
    matches!(ch, '“' | '”' | '‘' | '’')
}

fn is_apostrophe(text: &str, start: usize, end: usize) -> bool {
    let latin = |ch: Option<char>| ch.is_some_and(|ch| ch.script() == Script::Latin);
    latin(text[..start].chars().next_back()) && latin(text[end..].chars().next())
}

/// 汉字、假名、注音，以及中文标点与全角字符。
fn is_east_asian(ch: char) -> bool {
    matches!(ch, '\u{3000}'..='\u{303F}' | '\u{FF00}'..='\u{FFEF}')
        || matches!(
            ch.script(),
            Script::Han | Script::Hiragana | Script::Katakana | Script::Bopomofo
        )
}

#[cfg(test)]
mod tests {
    use super::han_quotes;

    fn quotes(text: &str) -> Vec<&str> {
        han_quotes(text)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    #[test]
    fn quotes_in_chinese_text_or_alone_use_the_han_font() {
        assert_eq!(quotes("“”"), ["“”"]);
        assert_eq!(quotes("“"), ["“"]);
        assert_eq!(quotes("他说“你好”"), ["“", "”"]);
        assert_eq!(quotes("他说“OK”"), ["“", "”"]);
        assert_eq!(quotes("‘，’"), ["‘", "’"]);
    }

    #[test]
    fn quotes_in_latin_text_and_apostrophes_stay() {
        assert!(quotes("“hello”").is_empty());
        assert!(quotes("“2026”").is_empty());
        assert!(quotes("don’t").is_empty());
        assert_eq!(quotes("他说‘don’t’"), ["‘", "’"]);
        assert!(quotes("没有引号").is_empty());
    }

    /// 各平台的字体环境里：中文里的引号和汉字同一个字族，西文里的和字母同一个；换了正文字体也一样。
    #[cfg(not(target_os = "ios"))]
    #[test]
    fn painter_draws_quotes_with_the_right_family() {
        use crate::color::Color;
        use crate::fonts::FontLibrary;
        use crate::text::font::FontSpec;
        use crate::text::{TextPainter, TextStyle};

        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut painter = TextPainter::new(library);
        let style = TextStyle::new(FontSpec::new(16.0, 20.0), 16.0, Color::rgb(0, 0, 0), 1.0);
        let han = painter.trace_families("中", &style);
        let latin = painter.trace_families("hello", &style);
        for text in ["“”", "他说“你好”", "‘单引号’"] {
            assert_eq!(painter.trace_families(text, &style), han, "{text}");
        }
        for text in ["“hello”", "don’t"] {
            assert_eq!(painter.trace_families(text, &style), latin, "{text}");
        }
    }
}
