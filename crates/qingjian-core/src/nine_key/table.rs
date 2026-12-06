//! 键码到拼音写法的查表，按键盘从全拼音节表生成。

use std::collections::HashMap;

use super::{INTERJECTIONS, Keypad, Position, interjection};
use crate::parser::{INITIALS, MAX_SYLLABLE_LEN, SYLLABLES};

/// 一种键盘的键码 → 写法的三张表，从全拼音节表（可选叠加模糊音补充音节）生成。
pub(crate) struct CodeTable {
    keypad: Keypad,

    /// 码 → 完整音节。
    syllables: HashMap<String, Vec<String>>,

    /// 码 → 音节或音节的前缀（末尾位置用）。
    prefixes: HashMap<String, Vec<String>>,

    /// 码 → 声母（简拼位置用）。
    initials: HashMap<String, Vec<&'static str>>,
}

impl CodeTable {
    pub(super) fn build(keypad: Keypad) -> Self {
        Self::build_with_extra(keypad, &[])
    }

    /// 按键盘与模糊音补充音节构造查表（补充音节用于 `z=zh` 下的 `zuang` 等不在标准音节表里的写法）。
    pub(crate) fn build_with_extra(keypad: Keypad, extra_syllables: &[String]) -> Self {
        let code = |letters: &str| keypad.codes(letters);
        let mut syllables: HashMap<String, Vec<String>> = HashMap::new();
        let mut prefixes: HashMap<String, Vec<String>> = HashMap::new();
        let mut add_syllable = |syllable: &str| {
            let entry = syllables.entry(code(syllable)).or_default();
            if !entry.iter().any(|known| known == syllable) {
                entry.push(syllable.to_owned());
            }
            for end in 1..=syllable.len() {
                let prefix = &syllable[..end];
                let entry = prefixes.entry(code(prefix)).or_default();
                if !entry.iter().any(|known| known == prefix) {
                    entry.push(prefix.to_owned());
                }
            }
        };
        for syllable in SYLLABLES {
            add_syllable(syllable);
        }
        for syllable in extra_syllables {
            add_syllable(syllable);
        }
        let mut initials: HashMap<String, Vec<&'static str>> = HashMap::new();
        for initial in INITIALS {
            initials.entry(code(initial)).or_default().push(initial);
        }
        Self {
            keypad,
            syllables,
            prefixes,
            initials,
        }
    }

    /// 这段码（键码与已选定字母）对应的全部完整音节（不含未打完前缀与声母）。
    pub(crate) fn complete_syllables(&self, span: &str) -> Vec<String> {
        if span.len() > 1 && interjection(span).is_some() {
            return vec![span.to_owned()];
        }
        let code = self.code(span);
        let fits = |text: &str| {
            span.bytes()
                .zip(text.bytes())
                .all(|(typed, letter)| !typed.is_ascii_lowercase() || typed == letter)
        };
        self.syllables
            .get(&code)
            .into_iter()
            .flatten()
            .filter(|text| fits(text))
            .cloned()
            .collect()
    }

    /// `span`（键码与已选定字母）能不能当一个位置；`last` 表示它一直到输入末尾，`pinned_here` 表示它从开头或 `'` 后起。
    /// 完整音节优先；末尾按前缀读（打完的音节也算前缀）；中间只有声母能当简拼。
    pub(super) fn position(
        &self,
        span: &str,
        start: usize,
        last: bool,
        pinned_here: bool,
    ) -> Option<Position> {
        let pinned = span.bytes().all(|b| b.is_ascii_lowercase());
        // 拼音列选定的叹词读法（ng / hm / hng）自成一个位置；数字不往这儿切，免得 64 多一种切法
        if pinned_here && span.len() > 1 && interjection(span).is_some() {
            return Some(Position {
                start,
                len: span.len(),
                alternatives: vec![span.to_owned()],
                complete: true,
                prefix: false,
                pinned,
            });
        }
        let code = self.code(span);
        let fits = |text: &str| {
            span.bytes()
                .zip(text.bytes())
                .all(|(typed, letter)| !typed.is_ascii_lowercase() || typed == letter)
        };
        let complete: Vec<&str> = self
            .syllables
            .get(&code)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .filter(|text| fits(text))
            .collect();
        let alternatives: Vec<String> = if last {
            self.prefixes
                .get(&code)
                .into_iter()
                .flatten()
                .filter(|text| fits(text))
                .cloned()
                .collect()
        } else if !complete.is_empty() {
            complete.iter().map(|text| (*text).to_owned()).collect()
        } else {
            self.initials
                .get(&code)
                .into_iter()
                .flatten()
                .filter(|text| fits(text))
                .map(|text| (*text).to_owned())
                .collect()
        };
        if alternatives.is_empty() {
            return None;
        }
        Some(Position {
            start,
            len: span.len(),
            alternatives,
            complete: !complete.is_empty(),
            prefix: last || complete.is_empty(),
            pinned,
        })
    }

    /// 从 `start` 起各种长度能读成的完整音节与叹词读法，外加一码的首字母；遇到 `'` 停。长的在前。
    pub(crate) fn spellings_from(&self, input: &str, start: usize) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        let limit = (start + MAX_SYLLABLE_LEN).min(input.len());
        for end in (start + 1..=limit).rev() {
            let span = &input[start..end];
            if span.contains('\'') {
                continue;
            }
            let code = self.code(span);
            let fits = |text: &str| {
                span.bytes()
                    .zip(text.bytes())
                    .all(|(typed, letter)| !typed.is_ascii_lowercase() || typed == letter)
            };
            let mut push = |text: &str| {
                if fits(text) && !found.iter().any(|known| known == text) {
                    found.push(text.to_owned());
                }
            };
            for text in self.syllables.get(&code).into_iter().flatten() {
                push(text);
            }
            for (text, _) in INTERJECTIONS {
                if text.len() > 1 && code == self.keypad.codes(text) {
                    push(text);
                }
            }
            if end == start + 1 {
                for text in self.prefixes.get(&code).into_iter().flatten() {
                    push(text);
                }
            }
        }
        found
    }

    /// 一段输入的码：键码原样，已选定的字母换成所在键的码。
    fn code(&self, span: &str) -> String {
        span.chars()
            .map(|c| self.keypad.code_of(c).unwrap_or(c))
            .collect()
    }
}
