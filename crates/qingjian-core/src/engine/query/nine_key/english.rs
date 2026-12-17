//! 九宫格 / 十四键中英混输：为随包英文词表按当前键盘惰性构建键码索引，
//! 支持数字键 / 十四键码直接查英文词（如 `277` → `app`、`65` → `ok`、`9434` → `WiFi`），
//! 并遵守中文模式英文候选数量上限（`english_max_in_chinese`）、最高位次（`english_min_position`）与中文优先规则。

use std::cmp::Reverse;

use qingjian_dictionary::WordList;

use crate::candidate::{Candidate, CandidateKind};
use crate::engine::{
    ENGLISH_COMPLETIONS, Engine, Learner, MIN_COMPLETION_FREQUENCY, MIN_COMPLETION_LETTERS,
};
use crate::nine_key::{Keypad, Lattice};

/// 词表里手工收录、无 wordfreq 统计的技术词（词频 0，如 `TailwindCSS` / `kubectl`）的等效词频（Zipf 3.8）。
const CURATED_ENGLISH_FREQ: u32 = 3800;

/// 中文切分完全通顺时，4 键及以上九键 / 十四键允许附带出现的随包英文词最低词频（Zipf 3.7，
/// 保留 `WiFi` / `rust` / `python` / `code` 等常用词，挡住 `dang` 等冷门碰撞）。个人词表与已学英文词不受此限。
const MIN_COMMON_ENGLISH_FREQ_4PLUS: u32 = 3700;

/// 中文切分完全通顺时，3 键九键 / 十四键允许附带出现的随包英文词最低词频（Zipf 4.5，
/// 避免 `426`(好) 混入 `Ian`、`284`(崔) 混入 `Aug`、`346`(定) 混入 `ego`）。
const MIN_COMMON_ENGLISH_FREQ_3: u32 = 4500;

/// 拼音切分不通顺（`unlikely_pinyin`）时，随包英文精确词的最低词频（Zipf 2.5，
/// 覆盖 `GitHub` / `docker` 等常见技术词，挡住罕见生僻缩写）。
const MIN_UNLIKELY_ENGLISH_FREQ: u32 = 2500;

/// 九键 / 十四键在已有中文候选时启用英文前缀补全的最短按键数：3 键（如 `976` 外婆）易与简拼重合，
/// 4 键起才补全。
const MIN_NINE_KEY_COMPLETION_KEYS: usize = 4;

/// 随包英文词表的键码索引：把全部纯 ASCII 字母词编成紧凑码串并按 `(码, 词频降序)` 排序，
/// 首次在九键 / 十四键下触发混输时惰性构建，单次查询 O(log N)。
pub(in crate::engine) struct KeypadWordIndex {
    codes: String,
    entries: Vec<KeypadEntry>,
}

struct KeypadEntry {
    code_start: u32,
    code_len: u16,
    word_index: u32,
    effective_freq: u32,
}

impl KeypadWordIndex {
    pub(super) fn build(words: &WordList, keypad: Keypad) -> Self {
        let mut codes = String::with_capacity(words.len() * 6);
        let mut entries = Vec::with_capacity(words.len());
        for (index, (code, _, freq)) in words.entries().enumerate() {
            if code.len() < 2
                || code.len() > usize::from(u16::MAX)
                || !code.bytes().all(|b| b.is_ascii_lowercase())
            {
                continue;
            }
            let Ok(code_start) = u32::try_from(codes.len()) else {
                break;
            };
            let Ok(word_index) = u32::try_from(index) else {
                break;
            };
            for ch in code.chars() {
                let Some(key) = keypad.code_of(ch) else {
                    codes.truncate(code_start as usize);
                    break;
                };
                codes.push(key);
            }
            let written = codes.len() - code_start as usize;
            if written != code.len() {
                continue;
            }
            entries.push(KeypadEntry {
                code_start,
                code_len: written as u16,
                word_index,
                effective_freq: effective_frequency(freq),
            });
        }
        codes.shrink_to_fit();
        entries.shrink_to_fit();
        entries.sort_by(|a, b| {
            entry_code(&codes, a)
                .cmp(entry_code(&codes, b))
                .then_with(|| b.effective_freq.cmp(&a.effective_freq))
                .then_with(|| a.word_index.cmp(&b.word_index))
        });
        Self { codes, entries }
    }

    fn code_of(&self, entry: &KeypadEntry) -> &str {
        entry_code(&self.codes, entry)
    }

    /// 精确等于 `code` 的全部条目（已按等效词频降序排好）。
    fn exact(&self, code: &str) -> &[KeypadEntry] {
        let start = self
            .entries
            .partition_point(|entry| self.code_of(entry) < code);
        let end =
            start + self.entries[start..].partition_point(|entry| self.code_of(entry) == code);
        &self.entries[start..end]
    }

    /// 以 `prefix` 开头且严格更长的常用词条目（按等效词频降序取前 `limit` 条）。
    fn complete(&self, prefix: &str, limit: usize) -> Vec<&KeypadEntry> {
        if prefix.is_empty() || limit == 0 {
            return Vec::new();
        }
        let start = self
            .entries
            .partition_point(|entry| self.code_of(entry) < prefix);
        let mut hits: Vec<&KeypadEntry> = self.entries[start..]
            .iter()
            .take_while(|entry| self.code_of(entry).starts_with(prefix))
            .filter(|entry| {
                self.code_of(entry).len() > prefix.len()
                    && entry.effective_freq >= MIN_COMPLETION_FREQUENCY
            })
            .collect();
        hits.sort_by(|a, b| {
            b.effective_freq
                .cmp(&a.effective_freq)
                .then_with(|| a.code_len.cmp(&b.code_len))
                .then_with(|| a.word_index.cmp(&b.word_index))
        });
        hits.truncate(limit);
        hits
    }
}

fn entry_code<'a>(codes: &'a str, entry: &KeypadEntry) -> &'a str {
    let start = entry.code_start as usize;
    &codes[start..start + usize::from(entry.code_len)]
}

fn effective_frequency(freq: u32) -> u32 {
    if freq == 0 {
        CURATED_ENGLISH_FREQ
    } else {
        freq
    }
}

/// 词条的 ASCII 小写编码是否满足用户当前输入（已选定的小写字母位必须精确对齐，键码位任意匹配同键字母）。
fn matches_typed_letters(word_code: &str, keys: &str) -> bool {
    word_code.len() >= keys.len()
        && keys
            .bytes()
            .zip(word_code.bytes())
            .all(|(typed, letter)| !typed.is_ascii_lowercase() || typed == letter)
}

/// 是否存在从起点到终点全部由完整音节构成（不含未打完前缀或中间单码简拼）的路径。
fn has_all_complete_path(lattice: &Lattice) -> bool {
    let end = lattice.end();
    if end == 0 {
        return false;
    }
    let mut reachable = vec![false; end + 1];
    reachable[0] = true;
    for start in 0..end {
        if !reachable[start] {
            continue;
        }
        for edge in lattice.edges_at(start) {
            if edge.position.complete {
                reachable[edge.next] = true;
            }
        }
    }
    reachable[end]
}

/// 是否处于正常中文组句中途：前面全部由完整音节构成（至少已打完一个 2 键以上完整音节），
/// 仅末尾位置是刚开始敲的声母/音节前缀（如 `965` = `wo'j…`）。
/// 这种情形下英文词仍可作为备选放在第 2 位，但不应抢占中文首选并把拼音行翻成 `XML`。
fn has_natural_pinyin_prefix(lattice: &Lattice) -> bool {
    let end = lattice.end();
    if end < 3 {
        return false;
    }
    let mut complete_reachable = vec![false; end + 1];
    complete_reachable[0] = true;
    for start in 0..end {
        if !complete_reachable[start] {
            continue;
        }
        for edge in lattice.edges_at(start) {
            if edge.next == end {
                if start >= 2 {
                    return true;
                }
            } else if edge.position.complete {
                complete_reachable[edge.next] = true;
            }
        }
    }
    false
}

impl Engine {
    /// 九宫格 / 十四键中英混输：把键码串命中的英文词按规则插入候选列表。
    pub(super) fn insert_nine_key_english(
        &self,
        keys: &str,
        lattice: &Lattice,
        tail: &str,
        items: &mut Vec<Candidate>,
    ) {
        if !self.english_in_chinese
            || self.english_max_in_chinese == 0
            || keys.len() < 2
            || keys.contains('\'')
        {
            return;
        }
        let user_english = self.learner.user_english();
        if user_english.is_none() && self.english.is_none() {
            return;
        }
        let mut code = String::with_capacity(keys.len());
        for ch in keys.chars() {
            let mapped = self.keypad.code_of(ch).unwrap_or(ch);
            if !self.keypad.is_code(mapped) {
                return;
            }
            code.push(mapped);
        }

        let unlikely_pinyin = !tail.is_empty() || !has_all_complete_path(lattice);
        let has_chinese = !items.is_empty();
        // 整段键码本身能顺畅读成完整中文音节时，最多只附带 1 条高频 / 已学英文词，避免挤占手机候选条
        let budget_limit = if !unlikely_pinyin && has_chinese {
            self.english_max_in_chinese.min(1)
        } else {
            self.english_max_in_chinese
        };
        if budget_limit == 0 {
            return;
        }

        // (显示词, 个人权重, 是否来自个人英文词表, 等效词频)
        let mut exact_matches: Vec<(String, u32, bool, u32)> = Vec::new();
        if let Some(words) = user_english {
            for (word_code, word, freq) in words.entries() {
                if word_code.len() == code.len()
                    && word_code.bytes().all(|b| b.is_ascii_lowercase())
                    && self.keypad.codes(word_code) == code
                    && matches_typed_letters(word_code, keys)
                    && !exact_matches
                        .iter()
                        .any(|(known, ..)| known.eq_ignore_ascii_case(word))
                {
                    exact_matches.push((
                        word.to_owned(),
                        self.learner.weight(word),
                        true,
                        effective_frequency(freq),
                    ));
                }
            }
        }
        if let Some(words) = self.english.as_ref() {
            self.ensure_nine_key_english_index(words);
            let cache = self.nine_key_english_index.borrow();
            if let Some((_, index)) = cache.as_ref() {
                for entry in index.exact(&code) {
                    let Some((word_code, word, _)) = words.get_at(entry.word_index as usize) else {
                        continue;
                    };
                    if !matches_typed_letters(word_code, keys) {
                        continue;
                    }
                    let weight = self.learner.weight(word);
                    if !unlikely_pinyin && has_chinese && weight == 0 {
                        // 正常中文短音节（2 键如 22/64/43）不放未学过的随包英文短词干扰；
                        // 3 键仅放极高频常用词，4 键及以上放常见英文词与技术词（如 WiFi / rust）
                        let threshold = match keys.len() {
                            0..=2 => u32::MAX,
                            3 => MIN_COMMON_ENGLISH_FREQ_3,
                            _ => MIN_COMMON_ENGLISH_FREQ_4PLUS,
                        };
                        if entry.effective_freq < threshold {
                            continue;
                        }
                    } else if has_chinese
                        && weight == 0
                        && entry.effective_freq < MIN_UNLIKELY_ENGLISH_FREQ
                    {
                        continue;
                    }
                    if exact_matches
                        .iter()
                        .any(|(known, ..)| known.eq_ignore_ascii_case(word))
                    {
                        continue;
                    }
                    exact_matches.push((word.to_owned(), weight, false, entry.effective_freq));
                    if exact_matches.len() >= budget_limit * 4 {
                        break;
                    }
                }
            }
        }
        exact_matches.sort_by_key(|(word, weight, is_user, freq)| {
            (
                Reverse(*weight),
                Reverse(*is_user),
                Reverse(*freq),
                word.clone(),
            )
        });
        exact_matches.truncate(budget_limit);

        let mut completions: Vec<String> = Vec::new();
        let remaining = budget_limit
            .saturating_sub(exact_matches.len())
            .min(ENGLISH_COMPLETIONS);
        let min_completion_keys = if has_chinese {
            MIN_NINE_KEY_COMPLETION_KEYS.max(MIN_COMPLETION_LETTERS)
        } else {
            MIN_COMPLETION_LETTERS
        };
        if remaining > 0 && unlikely_pinyin && keys.len() >= min_completion_keys {
            if let Some(words) = user_english {
                let mut user_hits: Vec<(&str, u32)> = words
                    .entries()
                    .filter(|(word_code, _, _)| {
                        word_code.len() > code.len()
                            && word_code.bytes().all(|b| b.is_ascii_lowercase())
                            && self.keypad.codes(word_code).starts_with(&code)
                            && matches_typed_letters(word_code, keys)
                    })
                    .map(|(_, word, freq)| (word, freq))
                    .collect();
                user_hits.sort_by(|a, b| {
                    self.learner
                        .weight(b.0)
                        .cmp(&self.learner.weight(a.0))
                        .then_with(|| b.1.cmp(&a.1))
                        .then_with(|| a.0.cmp(b.0))
                });
                for (word, _) in user_hits {
                    if completions.len() >= remaining {
                        break;
                    }
                    if !exact_matches
                        .iter()
                        .any(|(known, ..)| known.eq_ignore_ascii_case(word))
                        && !completions
                            .iter()
                            .any(|known| known.eq_ignore_ascii_case(word))
                    {
                        completions.push(word.to_owned());
                    }
                }
            }
            if completions.len() < remaining
                && let Some(words) = self.english.as_ref()
            {
                self.ensure_nine_key_english_index(words);
                let cache = self.nine_key_english_index.borrow();
                if let Some((_, index)) = cache.as_ref() {
                    let need = remaining - completions.len();
                    for entry in index.complete(&code, need * 4) {
                        if completions.len() >= remaining {
                            break;
                        }
                        let Some((word_code, word, _)) = words.get_at(entry.word_index as usize)
                        else {
                            continue;
                        };
                        if !matches_typed_letters(word_code, keys) {
                            continue;
                        }
                        if exact_matches
                            .iter()
                            .any(|(known, ..)| known.eq_ignore_ascii_case(word))
                            || completions
                                .iter()
                                .any(|known| known.eq_ignore_ascii_case(word))
                        {
                            continue;
                        }
                        completions.push(word.to_owned());
                    }
                }
            }
        }

        if exact_matches.is_empty() && completions.is_empty() {
            return;
        }

        let top_english_weight = exact_matches.first().map_or(0, |(_, w, ..)| *w);
        let top_is_exact_common =
            exact_matches
                .first()
                .is_some_and(|(_, weight, is_user, freq)| {
                    *weight > 0 || *is_user || *freq >= MIN_UNLIKELY_ENGLISH_FREQ
                });
        let chosen_chinese = items
            .first()
            .filter(|c| c.kind == CandidateKind::Chinese)
            .map_or(0, |c| {
                let reading = c.syllables.concat();
                self.learner.choice_weight(&reading, &c.text)
            });
        let short_english = top_english_weight == 0 && keys.len() <= 2;
        let natural_prefix = tail.is_empty() && has_natural_pinyin_prefix(lattice);
        let english_first = !self.chinese_first
            && unlikely_pinyin
            && !natural_prefix
            && !short_english
            && chosen_chinese <= top_english_weight
            && top_is_exact_common;

        let mut position = if items.is_empty() || english_first {
            0
        } else {
            1
        };
        for (word, ..) in exact_matches {
            items.insert(position, self.english_candidate(&word));
            position += 1;
        }
        for word in completions {
            items.insert(position, self.english_candidate(&word));
            position += 1;
        }
    }

    fn ensure_nine_key_english_index(&self, words: &WordList) {
        let needs_build = self
            .nine_key_english_index
            .borrow()
            .as_ref()
            .is_none_or(|(keypad, _)| *keypad != self.keypad);
        if needs_build {
            let built = KeypadWordIndex::build(words, self.keypad);
            *self.nine_key_english_index.borrow_mut() = Some((self.keypad, built));
        }
    }
}
