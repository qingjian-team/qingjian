//! 输入习惯的 `.qjz` 导入导出（`qingjian_format::Kind::LearnedHabits`）。
//!
//! - 导出包含 [`FrequencyLearner::files`] 对应的全部学习表（含词语接续与日期，不含生词本与统计）。
//! - 导入时次数取较大值、日期取较晚值，同一文件导入两次幂等；本机没有的词加进来，同一词拼音不同时保留本机读音。

mod undo;

pub use undo::ImportHabitsDelta;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use qingjian_core::sentence::UserNgram;
use qingjian_format::{Container, Kind, Metadata, Writer, qjz};

use super::decay::Decay;
use super::{AUTO_USER_WORD_FREQUENCY, FrequencyLearner, USER_WORD_FREQUENCY};
use crate::LearningError;

const TAG_FREQ: [u8; 4] = *b"FREQ";
const TAG_FDAY: [u8; 4] = *b"FDAY";
const TAG_WORD: [u8; 4] = *b"WORD";
const TAG_CODE: [u8; 4] = *b"CODE";
const TAG_NGRM: [u8; 4] = *b"NGRM";
const TAG_CHCE: [u8; 4] = *b"CHCE";
const TAG_ENGL: [u8; 4] = *b"ENGL";
const TAG_EDAY: [u8; 4] = *b"EDAY";
const TAG_TYPO: [u8; 4] = *b"TYPO";
const TAG_TDAY: [u8; 4] = *b"TDAY";
const TAG_DEMO: [u8; 4] = *b"DEMO";
const TAG_DDAY: [u8; 4] = *b"DDAY";
const TAG_CLOD: [u8; 4] = *b"CLOD";
const TAG_CDAY: [u8; 4] = *b"CDAY";

/// 导入 `.qjz` 输入习惯的合并结果。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ImportHabitsReport {
    pub added: usize,

    pub existing: usize,
}

/// 导入时解包用的临时文件，每次一个名字：同一进程里同时导入两份也不互相覆盖。
fn import_temp_file() -> PathBuf {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "qingjian-habits-import-{}-{}.qj",
        std::process::id(),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ))
}

impl FrequencyLearner {
    /// 把全部输入习惯（含搭配与日期）打进 `.qjz` 文件，返回导出的可见习惯条数。
    pub fn export_qjz(&mut self, target: &Path) -> Result<usize, LearningError> {
        let _ = self.sync_from_disk();
        let count = self.habit_count();
        let metadata = Metadata {
            name: "青简输入习惯".to_owned(),
            entries: count as u64,
            ..Metadata::default()
        };
        let mut writer = Writer::new(Kind::LearnedHabits, &metadata)?;
        for (tag, content) in self.serialize_sections() {
            writer = writer.section(tag, content.as_bytes());
        }
        let temp_qj = target.with_extension("habits.qj.tmp");
        let result = writer
            .write_to(&temp_qj)
            .and_then(|()| qjz::compress(&temp_qj, target));
        let _ = std::fs::remove_file(&temp_qj);
        result?;
        Ok(count)
    }

    /// 从 `.qjz` 文件导入并合并到当前学习数据，返回合并统计与撤销用的记录。
    /// 调用方合并后可调用 `flush()` 落盘。
    pub fn import_qjz(
        &mut self,
        source: &Path,
    ) -> Result<(ImportHabitsReport, ImportHabitsDelta), LearningError> {
        let _ = self.sync_from_disk();
        let temp_qj = import_temp_file();
        let unpack = qjz::unpack(source, &temp_qj, Kind::LearnedHabits);
        if let Err(error) = unpack {
            let _ = std::fs::remove_file(&temp_qj);
            return Err(LearningError::Format(error));
        }
        let parsed = (|| -> Result<FrequencyLearner, LearningError> {
            let container = Container::open(&temp_qj, Kind::LearnedHabits)?;
            Self::from_container(&container)
        })();
        let _ = std::fs::remove_file(&temp_qj);
        let incoming = parsed?;

        let delta = self.import_delta(&incoming);
        let report = self.merge_from(&incoming);
        Ok((report, delta))
    }

    /// 按「次数取大、日期取晚、本机已有拼音保留」规则合并另一份 `FrequencyLearner`。
    pub fn merge_from(&mut self, incoming: &Self) -> ImportHabitsReport {
        let mut added = 0_usize;
        let mut existing = 0_usize;

        // 1. 拼音自造词：缺失的加进来，同词保留本机拼音
        for (text, pinyin) in &incoming.words {
            let inc_auto = incoming.auto_words.contains(text);
            if self.words.contains_key(text) {
                existing += 1;
                if !inc_auto && self.auto_words.remove(text) {
                    self.words_dirty = true;
                }
            } else {
                self.words.insert(text.clone(), pinyin.clone());
                if inc_auto {
                    self.auto_words.insert(text.clone());
                }
                self.words_dirty = true;
                added += 1;
            }
        }
        if self.words_dirty {
            self.rebuild_words();
        }

        // 2. 形码自造词：缺失的加进来，已有保留本机编码
        for (scheme, text, code) in incoming.code_words.iter() {
            if self.code_words.get(scheme, text).is_some() {
                existing += 1;
            } else {
                self.code_words.learn(scheme, text, code);
                added += 1;
            }
        }

        // 3. 词频与日期：次数取大、日期取晚；非用户词计入 added / existing
        for (text, inc) in &incoming.counts {
            let is_chosen_only = incoming.is_chosen_only(text);
            match self.counts.get_mut(text) {
                Some(ours) => {
                    if is_chosen_only {
                        existing += 1;
                    }
                    let count = ours.count.max(inc.count);
                    let day = ours.last_used.max(inc.last_used);
                    if count != ours.count || day != ours.last_used {
                        ours.count = count;
                        ours.last_used = day;
                        self.dirty = true;
                    }
                }
                None => {
                    if is_chosen_only {
                        added += 1;
                    }
                    self.counts.insert(text.clone(), *inc);
                    self.dirty = true;
                }
            }
        }

        // 4. 个人 n-gram：取较大值
        if !incoming.ngram.is_empty() {
            self.ngram.merge_max(&incoming.ngram);
            self.ngram_dirty = true;
        }

        // 5. 按输入串的选择：次数取大
        for (input, texts) in &incoming.choices {
            let target = self.choices.entry(input.clone()).or_default();
            for (text, &count) in texts {
                let slot = target.entry(text.clone()).or_insert(0);
                if count > *slot {
                    *slot = count;
                    self.choices_dirty = true;
                }
            }
        }

        // 6. 英文词：次数取大、日期取晚
        for (lower, (word, inc)) in &incoming.english {
            match self.english.get_mut(lower) {
                Some((ours_word, ours)) => {
                    existing += 1;
                    if inc.last_used > ours.last_used {
                        *ours_word = word.clone();
                        self.english_dirty = true;
                    }
                    let count = ours.count.max(inc.count);
                    let day = ours.last_used.max(inc.last_used);
                    if count != ours.count || day != ours.last_used {
                        ours.count = count;
                        ours.last_used = day;
                        self.english_dirty = true;
                    }
                }
                None => {
                    self.english.insert(lower.clone(), (word.clone(), *inc));
                    self.english_dirty = true;
                    added += 1;
                }
            }
        }
        if self.english_dirty {
            self.rebuild_english();
        }

        // 7. 纠错表：次数取大、日期取晚
        for (typed, intended_map) in &incoming.typos {
            let target = self.typos.entry(typed.clone()).or_default();
            for (intended, inc) in intended_map {
                match target.get_mut(intended) {
                    Some(ours) => {
                        existing += 1;
                        let count = ours.count.max(inc.count);
                        let day = ours.last_used.max(inc.last_used);
                        if count != ours.count || day != ours.last_used {
                            ours.count = count;
                            ours.last_used = day;
                            self.typos_dirty = true;
                        }
                    }
                    None => {
                        target.insert(
                            intended.clone(),
                            Decay::from_parts(inc.count, inc.last_used),
                        );
                        self.typos_dirty = true;
                        added += 1;
                    }
                }
            }
        }

        // 8. 降权词：次数取大、日期取晚
        for (input, texts) in &incoming.demoted {
            let target = self.demoted.entry(input.clone()).or_default();
            for (text, &count) in texts {
                let inc_day = incoming
                    .demoted_days
                    .get(&(input.clone(), text.clone()))
                    .copied();
                match target.get_mut(text) {
                    Some(ours) => {
                        existing += 1;
                        if count > *ours {
                            *ours = count;
                            self.demoted_dirty = true;
                        }
                        if let Some(day) = inc_day {
                            let slot = self
                                .demoted_days
                                .entry((input.clone(), text.clone()))
                                .or_insert(0);
                            if day > *slot {
                                *slot = day;
                                self.demoted_dirty = true;
                            }
                        }
                    }
                    None => {
                        target.insert(text.clone(), count);
                        if let Some(day) = inc_day {
                            self.demoted_days.insert((input.clone(), text.clone()), day);
                        }
                        self.demoted_dirty = true;
                        added += 1;
                    }
                }
            }
        }

        // 9. 已删除的联想：并集、日期取晚
        for text in &incoming.cloud_blocked {
            let inc_day = incoming.cloud_blocked_days.get(text).copied();
            if self.cloud_blocked.contains(text) {
                existing += 1;
                if let Some(day) = inc_day {
                    let slot = self.cloud_blocked_days.entry(text.clone()).or_insert(0);
                    if day > *slot {
                        *slot = day;
                        self.cloud_blocked_dirty = true;
                    }
                }
            } else {
                self.cloud_blocked.insert(text.clone());
                if let Some(day) = inc_day {
                    self.cloud_blocked_days.insert(text.clone(), day);
                }
                self.cloud_blocked_dirty = true;
                added += 1;
            }
        }

        ImportHabitsReport { added, existing }
    }

    fn from_container(container: &Container) -> Result<Self, LearningError> {
        let tags = [
            TAG_FREQ, TAG_FDAY, TAG_WORD, TAG_CODE, TAG_NGRM, TAG_CHCE, TAG_ENGL, TAG_EDAY,
            TAG_TYPO, TAG_TDAY, TAG_DEMO, TAG_DDAY, TAG_CLOD, TAG_CDAY,
        ];
        let mut sections = Vec::new();
        for tag in tags {
            if let Ok(text) = container.text(tag) {
                sections.push((tag, (*text).to_owned()));
            }
        }
        let mut learner = Self::default();
        learner.load_sections(&sections);
        Ok(learner)
    }

    fn load_sections(&mut self, sections: &[([u8; 4], String)]) {
        let get = |tag: [u8; 4]| -> Option<&str> {
            sections
                .iter()
                .find(|(t, _)| *t == tag)
                .map(|(_, s)| s.as_str())
        };
        let fallback_day = self.today.get();
        if let Some(s) = get(TAG_FREQ) {
            self.load_counts(s, fallback_day);
        }
        if let Some(s) = get(TAG_FDAY) {
            self.load_days(s);
        }
        if let Some(s) = get(TAG_WORD) {
            self.load_words(s);
        }
        if let Some(s) = get(TAG_CODE) {
            self.code_words.load(s);
        }
        if let Some(s) = get(TAG_NGRM) {
            self.ngram = UserNgram::parse_lenient(s).0;
        }
        if let Some(s) = get(TAG_CHCE) {
            self.load_choices(s);
        }
        if let Some(s) = get(TAG_ENGL) {
            self.load_english(s, fallback_day);
        }
        if let Some(s) = get(TAG_EDAY) {
            self.load_english_days(s);
        }
        if let Some(s) = get(TAG_TYPO) {
            self.load_typos(s, fallback_day);
        }
        if let Some(s) = get(TAG_TDAY) {
            self.load_typos_days(s);
        }
        if let Some(s) = get(TAG_DEMO) {
            self.load_demoted(s);
        }
        if let Some(s) = get(TAG_DDAY) {
            self.load_demoted_days(s);
        }
        if let Some(s) = get(TAG_CLOD) {
            self.load_cloud_blocked(s);
        }
        if let Some(s) = get(TAG_CDAY) {
            self.load_cloud_blocked_days(s);
        }
    }

    fn serialize_sections(&self) -> Vec<([u8; 4], String)> {
        let mut freq = String::new();
        let mut fday = String::new();
        let mut counts: Vec<(&String, &Decay)> = self.counts.iter().collect();
        counts.sort_by(|a, b| a.0.cmp(b.0));
        for (text, decay) in counts {
            freq.push_str(&format!("{text}\t{}\n", decay.count));
            fday.push_str(&format!("{text}\t{}\n", decay.last_used));
        }

        let mut word = String::new();
        for (text, pinyin) in &self.words {
            if self.auto_words.contains(text) {
                word.push_str(&format!(
                    "{text}\t{pinyin}\t{AUTO_USER_WORD_FREQUENCY}\tauto\n"
                ));
            } else {
                word.push_str(&format!("{text}\t{pinyin}\t{USER_WORD_FREQUENCY}\n"));
            }
        }

        let code = self.code_words.render();
        let ngrm = self.ngram.to_tsv();

        let mut chce = String::new();
        let mut choices: Vec<(&String, &String, u32)> = self
            .choices
            .iter()
            .flat_map(|(i, ts)| ts.iter().map(move |(t, &c)| (i, t, c)))
            .collect();
        choices.sort();
        for (input, text, count) in choices {
            chce.push_str(&format!("{input}\t{text}\t{count}\n"));
        }

        let mut engl = String::new();
        let mut eday = String::new();
        for (lower, (text, decay)) in &self.english {
            engl.push_str(&format!("{text}\t{}\n", decay.count));
            eday.push_str(&format!("{lower}\t{}\n", decay.last_used));
        }

        let mut typo = String::new();
        let mut tday = String::new();
        let mut typos: Vec<(&String, &String, &Decay)> = self
            .typos
            .iter()
            .flat_map(|(t, is)| is.iter().map(move |(i, d)| (t, i, d)))
            .collect();
        typos.sort_by(|a, b| a.0.cmp(b.0).then_with(|| a.1.cmp(b.1)));
        for (typed, intended, decay) in typos {
            typo.push_str(&format!("{typed}\t{intended}\t{}\n", decay.count));
            tday.push_str(&format!("{typed}\t{intended}\t{}\n", decay.last_used));
        }

        let mut demo = String::new();
        let mut dday = String::new();
        let mut demoted: Vec<(&String, &String, u32)> = self
            .demoted
            .iter()
            .flat_map(|(i, ts)| ts.iter().map(move |(t, &c)| (i, t, c)))
            .collect();
        demoted.sort();
        for (input, text, count) in demoted {
            demo.push_str(&format!("{input}\t{text}\t{count}\n"));
            if let Some(&day) = self.demoted_days.get(&(input.clone(), text.clone())) {
                dday.push_str(&format!("{input}\t{text}\t{day}\n"));
            }
        }

        let mut clod = String::new();
        let mut cday = String::new();
        for text in &self.cloud_blocked {
            clod.push_str(&format!("{text}\n"));
            if let Some(&day) = self.cloud_blocked_days.get(text) {
                cday.push_str(&format!("{text}\t{day}\n"));
            }
        }

        vec![
            (TAG_FREQ, freq),
            (TAG_FDAY, fday),
            (TAG_WORD, word),
            (TAG_CODE, code),
            (TAG_NGRM, ngrm),
            (TAG_CHCE, chce),
            (TAG_ENGL, engl),
            (TAG_EDAY, eday),
            (TAG_TYPO, typo),
            (TAG_TDAY, tday),
            (TAG_DEMO, demo),
            (TAG_DDAY, dday),
            (TAG_CLOD, clod),
            (TAG_CDAY, cday),
        ]
    }
}
