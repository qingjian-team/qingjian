//! 云端词逐段对齐后的读音：汉字可简拼，连续英文字母和数字须照原文输入。

use super::script::is_han;
use crate::parser;

pub(super) enum Reading<'a> {
    Pinyin(&'a str),
    Literal(&'a str),
}

pub(super) fn align<'a>(mut text: &str, syllables: &'a [String]) -> Option<Vec<Reading<'a>>> {
    let mut readings = Vec::new();
    for syllable in syllables {
        if !readings.is_empty() {
            text = text.trim_start_matches(' ');
        }
        let ch = text.chars().next()?;
        if is_han(ch) && parser::is_syllable(syllable) {
            readings.push(Reading::Pinyin(syllable));
            text = &text[ch.len_utf8()..];
        } else {
            let len = text.bytes().take_while(u8::is_ascii_alphanumeric).count();
            if len == 0 || !text[..len].eq_ignore_ascii_case(syllable) {
                return None;
            }
            readings.push(Reading::Literal(syllable));
            text = &text[len..];
        }
    }
    (text.is_empty()
        && readings
            .iter()
            .any(|reading| matches!(reading, Reading::Pinyin(_))))
    .then_some(readings)
}

#[cfg(test)]
mod tests {
    use super::align;
    use crate::engine::prediction::fuzzy::mismatch_count;

    #[test]
    fn alphanumeric_model_name_is_one_literal() {
        let syllables = ["yong".to_owned(), "v4".to_owned()];
        let readings = align("用V4", &syllables).unwrap();
        assert_eq!(mismatch_count("yongv4", readings), 0);
        assert!(align("用V5", &syllables).is_none());
    }
}
