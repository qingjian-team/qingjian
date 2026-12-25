//! 常见错音纠错表索引与查询。
//!
//! 随包文件为 6 列 UTF-8 TSV（`#` 开头为注释）：
//! `词\t无调误读拼音\t带调正确拼音\t错字索引(0-based)\t带调正音标注\t说明`
//! 支持一词多错音（多行）与多字同错（索引与正音逗号分隔）。

use std::collections::{HashMap, HashSet};

use super::{MisreadingEntry, MisreadingLineError};
use crate::candidate::CharReading;
use crate::nine_key::Keypad;

/// 常见错音纠错表：支持按音节序列（全拼 / 双拼）和并键码串（九宫格 / 十四键）O(1) 查词。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MisreadingTable {
    entries: Vec<MisreadingEntry>,

    /// 空格分隔的无调误读音节串 → 条目下标列表（如 `"teng man"`）。
    by_wrong: HashMap<String, Vec<usize>>,

    /// 九宫格数字串 → 条目下标列表（如 `"8364626"`）。
    by_nine: HashMap<String, Vec<usize>>,

    /// 十四键码串 → 条目下标列表。
    by_fourteen: HashMap<String, Vec<usize>>,
}

impl MisreadingTable {
    /// 从 6 列 TSV 文本读表。空行与 `#` 开头注释行跳过；`(词, 无调误读拼音)` 重复行保留首条。
    pub fn parse(text: &str) -> Result<Self, MisreadingLineError> {
        let mut entries = Vec::new();
        let mut by_wrong: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_nine: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_fourteen: HashMap<String, Vec<usize>> = HashMap::new();
        let mut seen: HashSet<(String, String)> = HashSet::new();

        for (index, raw) in text.lines().enumerate() {
            let line = index + 1;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = trimmed.split('\t').map(str::trim).collect();
            let err = |reason: String| MisreadingLineError { line, reason };
            if fields.len() < 5 {
                return Err(err(format!(
                    "expected at least 5 columns, found {}",
                    fields.len()
                )));
            }
            let word = fields[0];
            if word.is_empty() {
                return Err(err("empty word".to_owned()));
            }
            let char_count = word.chars().count();
            let wrong_syllables: Vec<String> = fields[1]
                .split_whitespace()
                .map(str::to_ascii_lowercase)
                .collect();
            if wrong_syllables.is_empty()
                || wrong_syllables
                    .iter()
                    .any(|s| !s.bytes().all(|b| b.is_ascii_lowercase()))
            {
                return Err(err(format!("bad wrong pinyin {:?}", fields[1])));
            }
            let correct_syllables: Vec<String> = fields[2]
                .split_whitespace()
                .map(strip_tone)
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| err(format!("bad correct pinyin {:?}", fields[2])))?;
            if correct_syllables.is_empty() {
                return Err(err("empty correct pinyin".to_owned()));
            }
            let raw_indices: Vec<&str> = fields[3].split(',').map(str::trim).collect();
            let raw_readings: Vec<&str> = fields[4].split(',').map(str::trim).collect();
            if raw_indices.is_empty() || raw_indices.len() != raw_readings.len() {
                return Err(err(format!(
                    "mismatched mark indices {:?} and readings {:?}",
                    fields[3], fields[4]
                )));
            }
            let mut marks = Vec::with_capacity(raw_indices.len());
            for (idx_str, reading) in raw_indices.into_iter().zip(raw_readings) {
                let char_index: usize = idx_str
                    .parse()
                    .map_err(|_| err(format!("bad char index {idx_str:?}")))?;
                if char_index >= char_count {
                    return Err(err(format!(
                        "char index {char_index} out of bounds for {word:?} (len {char_count})"
                    )));
                }
                if reading.is_empty() {
                    return Err(err("empty reading mark".to_owned()));
                }
                marks.push(CharReading {
                    index: char_index,
                    reading: reading.to_owned(),
                });
            }
            let wrong_key = wrong_syllables.join(" ");
            if !seen.insert((word.to_owned(), wrong_key.clone())) {
                continue;
            }
            let joined_wrong: String = wrong_syllables.concat();
            let nine_key = Keypad::Nine.codes(&joined_wrong);
            let fourteen_key = Keypad::Fourteen.codes(&joined_wrong);
            let entry_idx = entries.len();
            entries.push(MisreadingEntry {
                word: word.to_owned(),
                wrong_syllables,
                correct_syllables,
                marks,
            });
            by_wrong.entry(wrong_key).or_default().push(entry_idx);
            by_nine.entry(nine_key).or_default().push(entry_idx);
            by_fourteen.entry(fourteen_key).or_default().push(entry_idx);
        }

        Ok(Self {
            entries,
            by_wrong,
            by_nine,
            by_fourteen,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 按完整无调误读音节序列查词（如 `&["teng", "man"]`）。
    pub fn lookup_syllables(&self, syllables: &[&str]) -> Vec<&MisreadingEntry> {
        if self.entries.is_empty() || syllables.is_empty() {
            return Vec::new();
        }
        let key = syllables.join(" ");
        self.by_wrong
            .get(&key)
            .map(|indices| indices.iter().map(|&i| &self.entries[i]).collect())
            .unwrap_or_default()
    }

    /// 按九宫格或十四键原始码串（允许夹带拼音列选定的字母与 `'` 分隔符）精确查词。
    pub fn lookup_keypad(&self, keypad: Keypad, keys: &str) -> Vec<&MisreadingEntry> {
        if self.entries.is_empty() || keys.is_empty() {
            return Vec::new();
        }
        let mut codes = String::with_capacity(keys.len());
        let mut pinned_segments: Vec<Option<String>> = Vec::new();
        let mut current = String::new();
        let mut current_is_letters = false;
        let flush = |seg: &mut String, is_letters: bool, out: &mut Vec<Option<String>>| {
            if seg.is_empty() {
                return;
            }
            if is_letters {
                out.push(Some(std::mem::take(seg)));
            } else {
                seg.clear();
                out.push(None);
            }
        };
        for ch in keys.chars() {
            if ch == '\'' {
                flush(&mut current, current_is_letters, &mut pinned_segments);
                current_is_letters = false;
                continue;
            }
            if keypad.is_code(ch) {
                if current_is_letters {
                    flush(&mut current, true, &mut pinned_segments);
                    current_is_letters = false;
                }
                codes.push(ch);
                current.push(ch);
            } else if ch.is_ascii_lowercase()
                && let Some(code) = keypad.code_of(ch)
            {
                if !current_is_letters && !current.is_empty() {
                    flush(&mut current, false, &mut pinned_segments);
                }
                current_is_letters = true;
                codes.push(code);
                current.push(ch);
            } else {
                return Vec::new();
            }
        }
        flush(&mut current, current_is_letters, &mut pinned_segments);

        let map = match keypad {
            Keypad::Nine => &self.by_nine,
            Keypad::Fourteen => &self.by_fourteen,
        };
        let Some(indices) = map.get(&codes) else {
            return Vec::new();
        };
        let has_pinned = pinned_segments.iter().any(Option::is_some);
        indices
            .iter()
            .map(|&i| &self.entries[i])
            .filter(|entry| !has_pinned || matches_pinned(entry, &pinned_segments))
            .collect()
    }
}

/// 检查用户在拼音列选定的音节是否与错音条目的前缀一致。
fn matches_pinned(entry: &MisreadingEntry, segments: &[Option<String>]) -> bool {
    let mut syl_idx = 0;
    for seg in segments {
        let Some(pinned) = seg else {
            continue;
        };
        if entry.wrong_syllables.get(syl_idx).map(String::as_str) != Some(pinned.as_str()) {
            return false;
        }
        syl_idx += 1;
    }
    true
}

/// 去掉带调拼音末尾声调数字 `1`–`5`，校验剩余为纯小写 ASCII 字母。
fn strip_tone(syllable: &str) -> Option<String> {
    let lower = syllable.to_ascii_lowercase();
    let trimmed = lower.trim_end_matches(|c: char| matches!(c, '1'..='5'));
    if trimmed.is_empty() || !trimmed.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    Some(trimmed.to_owned())
}
