//! 输入习惯的查看、单条删除、完整快照还原（用于 50 步撤销）与全部清空。

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use foldhash::HashMap;
use qingjian_core::Learner;
use qingjian_core::sentence::WordTransitions;
use qingjian_dictionary::Dictionary;

use super::decay::Decay;
use super::{FrequencyLearner, RAW_MARK};
use crate::LearningError;

/// 输入习惯分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HabitKind {
    /// 自造词（含拼音用户词与形码自动组词）。
    Made,
    /// 选过的词（词库中已有、因选择次数提升排序）。
    Chosen,
    /// 英文词。
    English,
    /// 降权词。
    Demoted,
    /// 纠错（接受过的音节拼写纠正）。
    Typo,
    /// 已删除的联想（在候选中删掉的云联想，删掉记录后可再次出现）。
    CloudBlocked,
}

impl HabitKind {
    pub const ALL: [Self; 6] = [
        Self::Made,
        Self::Chosen,
        Self::English,
        Self::Demoted,
        Self::Typo,
        Self::CloudBlocked,
    ];
}

/// 唯一标识学习表中的一条可见记录。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum HabitKey {
    /// 拼音用户词（`user-words.tsv`）。
    UserWord(String),
    /// 形码自动组词（`user-code-words.tsv`：方案 id, 词）。
    CodeWord { scheme: String, text: String },
    /// 选过的词（`user.tsv`，且不在用户词表里）。
    Chosen(String),
    /// 英文词（小写键）。
    English(String),
    /// 降权词（输入串, 词）。
    Demoted { input: String, text: String },
    /// 纠错（敲错的, 正确的）。
    Typo { typed: String, intended: String },
    /// 已删除的云联想词句。
    CloudBlocked(String),
}

/// 设置页表格里展示的一条输入习惯。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HabitEntry {
    pub key: HabitKey,

    pub kind: HabitKind,

    /// 「词」列。
    pub word: String,

    /// 「输入」列（拼音、编码、敲错串或空）。
    pub keys: String,

    /// 最近一次使用、降权或删除的日期（unix 天数）；旧数据没有记录时为 `None`。
    pub day: Option<u64>,
}

/// 删掉一条记录前留下的完整数据，撤销时连同次数、日期、选择记录与 n-gram 转移一并放回。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HabitSnapshot {
    Word {
        text: String,
        pinyin: Option<String>,
        auto: bool,
        code_words: Vec<(String, String)>,
        count: Option<Decay>,
        choices: Vec<(String, u32)>,
        transitions: WordTransitions,
    },
    CodeWord {
        scheme: String,
        text: String,
        code: String,
        count: Option<Decay>,
        choices: Vec<(String, u32)>,
        transitions: WordTransitions,
    },
    English {
        lower: String,
        word: String,
        decay: Decay,
        /// 同一个词按候选选过时另有的词频、选择与转移，只有大小写不同的也在内。
        chosen: Vec<HabitSnapshot>,
    },
    Demoted {
        input: String,
        text: String,
        count: u32,
        day: Option<u64>,
    },
    Typo {
        typed: String,
        intended: String,
        decay: Decay,
    },
    CloudBlocked {
        text: String,
        day: Option<u64>,
    },
}

impl HabitSnapshot {
    fn transitions(&self) -> Vec<&WordTransitions> {
        match self {
            Self::Word { transitions, .. } | Self::CodeWord { transitions, .. } => {
                vec![transitions]
            }
            Self::English { chosen, .. } => chosen.iter().flat_map(Self::transitions).collect(),
            _ => Vec::new(),
        }
    }
}

impl FrequencyLearner {
    /// 整条删除一条敲错纠正记录（不按次递减）。
    pub fn forget_typo(&mut self, typed: &str, intended: &str) -> bool {
        let Some(intended_counts) = self.typos.get_mut(typed) else {
            return false;
        };
        let removed = intended_counts.remove(intended).is_some();
        if intended_counts.is_empty() {
            self.typos.remove(typed);
        }
        self.typos_dirty |= removed;
        removed
    }

    /// 删掉一条已屏蔽的云联想词句，让该联想以后可以再次出现。
    pub fn unblock_cloud(&mut self, text: &str) -> bool {
        let removed = self.cloud_blocked.remove(text);
        if removed {
            self.cloud_blocked_days.remove(text);
            self.cloud_blocked_dirty = true;
        }
        removed
    }

    /// 按方案删除一条形码自造词。
    pub fn forget_code_word(&mut self, scheme: &str, text: &str) -> bool {
        self.code_words.remove(scheme, text).is_some()
    }

    /// 有词频、又不在自造词里的词；英文词另有一类，在那边列。
    pub(super) fn is_chosen_only(&self, text: &str) -> bool {
        !self.words.contains_key(text)
            && !self.code_words.contains(text)
            && !self.english.contains_key(&text.to_ascii_lowercase())
    }

    /// 列出所有可在设置页展示的输入习惯，按日期从新到旧、同日期按词排序。
    /// `references` 用于给 `user.tsv` 里没有在 `user-choices.tsv` 里找到读音的「选过的词」补查拼音。
    pub fn list_habits(&self, references: &[Dictionary]) -> Vec<HabitEntry> {
        let mut entries = Vec::new();

        // 1. 自造词（拼音用户词）
        for (text, pinyin) in &self.words {
            entries.push(HabitEntry {
                key: HabitKey::UserWord(text.clone()),
                kind: HabitKind::Made,
                word: text.clone(),
                keys: pinyin.clone(),
                day: self.counts.get(text).map(|d| d.last_used),
            });
        }

        // 2. 自造词（形码自动组词，归进「自造词」，「输入」列写编码）
        for (scheme, text, code) in self.code_words.iter() {
            entries.push(HabitEntry {
                key: HabitKey::CodeWord {
                    scheme: scheme.to_owned(),
                    text: text.to_owned(),
                },
                kind: HabitKind::Made,
                word: text.to_owned(),
                keys: code.to_owned(),
                day: self.counts.get(text).map(|d| d.last_used),
            });
        }

        // 3. 选过的词（已在用户词 / 形码词里的不重复列）
        let mut chosen_words: Vec<(&str, u64)> = self
            .counts
            .iter()
            .filter(|(text, _)| self.is_chosen_only(text))
            .map(|(text, decay)| (text.as_str(), decay.last_used))
            .collect();
        chosen_words.sort_unstable_by(|a, b| a.0.cmp(b.0));

        // 先从 user-choices.tsv 反查每个词最常用的输入串
        let mut best_choice: HashMap<&str, (u32, &str)> = HashMap::default();
        for (input, texts) in &self.choices {
            for (text, &count) in texts {
                if text == RAW_MARK {
                    continue;
                }
                best_choice
                    .entry(text.as_str())
                    .and_modify(|(best_count, best_input)| {
                        if count > *best_count
                            || (count == *best_count && input.len() > best_input.len())
                        {
                            *best_count = count;
                            *best_input = input.as_str();
                        }
                    })
                    .or_insert((count, input.as_str()));
            }
        }

        // 没在 choices 里找到读音的词，从参考词库一次性线性扫出最高频读音
        let missing: HashSet<&str> = chosen_words
            .iter()
            .map(|(text, _)| *text)
            .filter(|text| !best_choice.contains_key(text))
            .collect();
        let mut dict_readings: HashMap<&str, (u32, String)> = HashMap::default();
        if !missing.is_empty() {
            for dict in references {
                for m in dict.entries() {
                    if !missing.contains(m.text) {
                        continue;
                    }
                    dict_readings
                        .entry(m.text)
                        .and_modify(|(freq, pinyin)| {
                            if m.frequency > *freq {
                                *freq = m.frequency;
                                *pinyin = m.pinyin.to_owned();
                            }
                        })
                        .or_insert_with(|| (m.frequency, m.pinyin.to_owned()));
                }
            }
        }

        for (text, day) in chosen_words {
            let keys = best_choice
                .get(text)
                .map(|(_, input)| (*input).to_owned())
                .or_else(|| dict_readings.get(text).map(|(_, pinyin)| pinyin.clone()))
                .unwrap_or_default();
            entries.push(HabitEntry {
                key: HabitKey::Chosen(text.to_owned()),
                kind: HabitKind::Chosen,
                word: text.to_owned(),
                keys,
                day: Some(day),
            });
        }

        // 4. 英文词；按候选选过的同一个词并在这一行，日期取晚的
        let mut english_days: HashMap<String, u64> = HashMap::default();
        for (text, decay) in &self.counts {
            let lower = text.to_ascii_lowercase();
            if self.english.contains_key(&lower) {
                let day = english_days.entry(lower).or_default();
                *day = (*day).max(decay.last_used);
            }
        }
        for (lower, (word, decay)) in &self.english {
            entries.push(HabitEntry {
                key: HabitKey::English(lower.clone()),
                kind: HabitKind::English,
                word: word.clone(),
                keys: lower.clone(),
                day: Some(
                    decay
                        .last_used
                        .max(english_days.get(lower).copied().unwrap_or(0)),
                ),
            });
        }

        // 5. 降权词
        for (input, texts) in &self.demoted {
            for text in texts.keys() {
                let day = self
                    .demoted_days
                    .get(&(input.clone(), text.clone()))
                    .copied();
                entries.push(HabitEntry {
                    key: HabitKey::Demoted {
                        input: input.clone(),
                        text: text.clone(),
                    },
                    kind: HabitKind::Demoted,
                    word: text.clone(),
                    keys: input.clone(),
                    day,
                });
            }
        }

        // 6. 纠错（word 是正确的目标音节，keys 是敲错的串）
        for (typed, intended_map) in &self.typos {
            for (intended, decay) in intended_map {
                entries.push(HabitEntry {
                    key: HabitKey::Typo {
                        typed: typed.clone(),
                        intended: intended.clone(),
                    },
                    kind: HabitKind::Typo,
                    word: intended.clone(),
                    keys: typed.clone(),
                    day: Some(decay.last_used),
                });
            }
        }

        // 7. 已删除的联想
        for text in &self.cloud_blocked {
            entries.push(HabitEntry {
                key: HabitKey::CloudBlocked(text.clone()),
                kind: HabitKind::CloudBlocked,
                word: text.clone(),
                keys: String::new(),
                day: self.cloud_blocked_days.get(text).copied(),
            });
        }

        entries.sort_by(|a, b| b.day.cmp(&a.day).then_with(|| a.word.cmp(&b.word)));
        entries
    }

    /// 删掉一条记录并返回它的完整快照，供撤销时还原全部次数、日期、选择与转移。
    pub fn remove_habit(&mut self, key: &HabitKey) -> Option<HabitSnapshot> {
        match key {
            HabitKey::UserWord(text) | HabitKey::Chosen(text) => {
                let pinyin = self.words.get(text).cloned();
                let auto = self.auto_words.contains(text);
                let code_words: Vec<(String, String)> = self
                    .code_words
                    .iter()
                    .filter(|(_, word, _)| *word == text.as_str())
                    .map(|(scheme, _, code)| (scheme.to_owned(), code.to_owned()))
                    .collect();
                let count = self.counts.get(text).copied();
                let choices: Vec<(String, u32)> = self
                    .choices
                    .iter()
                    .filter_map(|(input, texts)| texts.get(text).map(|&cnt| (input.clone(), cnt)))
                    .collect();
                let transitions = self.ngram.snapshot_word(text);
                if pinyin.is_none()
                    && code_words.is_empty()
                    && count.is_none()
                    && choices.is_empty()
                    && transitions.is_empty()
                {
                    return None;
                }
                self.forget(text);
                Some(HabitSnapshot::Word {
                    text: text.clone(),
                    pinyin,
                    auto,
                    code_words,
                    count,
                    choices,
                    transitions,
                })
            }
            HabitKey::CodeWord { scheme, text } => {
                let code = self.code_words.remove(scheme, text)?;
                // 只有在不再被其他表引用时才顺带清理同词的词频、选择与转移
                let still_referenced =
                    self.words.contains_key(text) || self.code_words.contains(text);
                let (count, choices, transitions) = if still_referenced {
                    (None, Vec::new(), WordTransitions::default())
                } else {
                    let count = self.counts.remove(text);
                    if count.is_some() {
                        self.dirty = true;
                    }
                    let choices: Vec<(String, u32)> = self
                        .choices
                        .iter()
                        .filter_map(|(input, texts)| {
                            texts.get(text).map(|&cnt| (input.clone(), cnt))
                        })
                        .collect();
                    let mut emptied = Vec::new();
                    for (input, texts) in &mut self.choices {
                        if texts.remove(text).is_some() {
                            self.choices_dirty = true;
                            if texts.is_empty() {
                                emptied.push(input.clone());
                            }
                        }
                    }
                    for input in emptied {
                        self.choices.remove(&input);
                    }
                    let transitions = self.ngram.snapshot_word(text);
                    if self.ngram.forget_word(text) > 0 {
                        self.ngram_dirty = true;
                    }
                    (count, choices, transitions)
                };
                Some(HabitSnapshot::CodeWord {
                    scheme: scheme.clone(),
                    text: text.clone(),
                    code,
                    count,
                    choices,
                    transitions,
                })
            }
            HabitKey::English(lower) => {
                let (word, decay) = self.english.remove(lower)?;
                let mut spellings: Vec<String> = self
                    .counts
                    .keys()
                    .filter(|text| text.eq_ignore_ascii_case(lower) && self.is_chosen_only(text))
                    .cloned()
                    .collect();
                if !spellings.contains(&word) && self.is_chosen_only(&word) {
                    spellings.push(word.clone());
                }
                let chosen = spellings
                    .into_iter()
                    .filter_map(|text| self.remove_habit(&HabitKey::Chosen(text)))
                    .collect();
                self.english_dirty = true;
                self.rebuild_english();
                Some(HabitSnapshot::English {
                    lower: lower.clone(),
                    word,
                    decay,
                    chosen,
                })
            }
            HabitKey::Demoted { input, text } => {
                let count = self.demoted.get(input)?.get(text).copied()?;
                let day = self
                    .demoted_days
                    .get(&(input.clone(), text.clone()))
                    .copied();
                self.undemote(input, text);
                Some(HabitSnapshot::Demoted {
                    input: input.clone(),
                    text: text.clone(),
                    count,
                    day,
                })
            }
            HabitKey::Typo { typed, intended } => {
                let decay = *self.typos.get(typed)?.get(intended)?;
                self.forget_typo(typed, intended);
                Some(HabitSnapshot::Typo {
                    typed: typed.clone(),
                    intended: intended.clone(),
                    decay,
                })
            }
            HabitKey::CloudBlocked(text) => {
                if !self.cloud_blocked.contains(text) {
                    return None;
                }
                let day = self.cloud_blocked_days.get(text).copied();
                self.unblock_cloud(text);
                Some(HabitSnapshot::CloudBlocked {
                    text: text.clone(),
                    day,
                })
            }
        }
    }

    /// 把 [`Self::remove_habit`] 留下的一批快照完整放回，用于撤销删除；接续表与查词索引放完再一次重建。
    pub fn restore_habits(&mut self, snapshots: &[HabitSnapshot]) {
        for snapshot in snapshots {
            self.restore_tables(snapshot);
        }
        let transitions: Vec<&WordTransitions> = snapshots
            .iter()
            .flat_map(HabitSnapshot::transitions)
            .filter(|transitions| !transitions.is_empty())
            .collect();
        if !transitions.is_empty() {
            self.ngram.restore_words(transitions);
            self.ngram_dirty = true;
        }
        if self.words_dirty {
            self.rebuild_words();
        }
        if self.english_dirty {
            self.rebuild_english();
        }
    }

    fn restore_tables(&mut self, snapshot: &HabitSnapshot) {
        match snapshot {
            HabitSnapshot::Word {
                text,
                pinyin,
                auto,
                code_words,
                count,
                choices,
                transitions: _,
            } => {
                if let Some(pinyin) = pinyin {
                    self.words.insert(text.clone(), pinyin.clone());
                    if *auto {
                        self.auto_words.insert(text.clone());
                    } else {
                        self.auto_words.remove(text);
                    }
                    self.words_dirty = true;
                }
                for (scheme, code) in code_words {
                    self.code_words.learn(scheme, text, code);
                }
                if let Some(decay) = count {
                    self.counts.insert(text.clone(), *decay);
                    self.dirty = true;
                }
                for (input, cnt) in choices {
                    self.choices
                        .entry(input.clone())
                        .or_default()
                        .insert(text.clone(), *cnt);
                    self.choices_dirty = true;
                }
            }
            HabitSnapshot::CodeWord {
                scheme,
                text,
                code,
                count,
                choices,
                transitions: _,
            } => {
                self.code_words.learn(scheme, text, code);
                if let Some(decay) = count {
                    self.counts.insert(text.clone(), *decay);
                    self.dirty = true;
                }
                for (input, cnt) in choices {
                    self.choices
                        .entry(input.clone())
                        .or_default()
                        .insert(text.clone(), *cnt);
                    self.choices_dirty = true;
                }
            }
            HabitSnapshot::English {
                lower,
                word,
                decay,
                chosen,
            } => {
                for snapshot in chosen {
                    self.restore_tables(snapshot);
                }
                self.english.insert(lower.clone(), (word.clone(), *decay));
                self.english_dirty = true;
            }
            HabitSnapshot::Demoted {
                input,
                text,
                count,
                day,
            } => {
                self.demoted
                    .entry(input.clone())
                    .or_default()
                    .insert(text.clone(), *count);
                if let Some(day) = day {
                    self.demoted_days
                        .insert((input.clone(), text.clone()), *day);
                }
                self.demoted_dirty = true;
            }
            HabitSnapshot::Typo {
                typed,
                intended,
                decay,
            } => {
                self.typos
                    .entry(typed.clone())
                    .or_default()
                    .insert(intended.clone(), *decay);
                self.typos_dirty = true;
            }
            HabitSnapshot::CloudBlocked { text, day } => {
                self.cloud_blocked.insert(text.clone());
                if let Some(day) = day {
                    self.cloud_blocked_days.insert(text.clone(), *day);
                }
                self.cloud_blocked_dirty = true;
            }
        }
    }

    /// 清空全部输入习惯（内存与磁盘文件一并清除）。
    /// 删除全部磁盘文件会让运行中的输入法在下次同步时检测到文件消失并随之清空内存。
    pub fn clear_all(&mut self) -> Result<(), LearningError> {
        self.clear_memory();
        if let Some(path) = self.path.clone() {
            for file in Self::files(&path) {
                match std::fs::remove_file(&file) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(error) => return Err(LearningError::Io(error)),
                }
            }
        }
        self.capture_sync();
        Ok(())
    }

    /// 习惯总条数（不含 n-gram 与按输入串选择明细，对应设置页展示条数）。
    pub fn habit_count(&self) -> usize {
        let chosen_only = self
            .counts
            .keys()
            .filter(|text| self.is_chosen_only(text))
            .count();
        self.words.len()
            + self.code_words.iter().count()
            + chosen_only
            + self.english.len()
            + self.demoted_count()
            + self.typo_count_total()
            + self.cloud_blocked.len()
    }
}
