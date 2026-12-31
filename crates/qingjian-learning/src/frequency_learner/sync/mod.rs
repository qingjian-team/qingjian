//! 多进程同步：输入法与设置程序各自打开同一组学习表时，写盘前与轮询时按文件戳和键指纹双向合并。
//!
//! 规则：
//! - 常规增删改由 [`FrequencyLearner::flush`] 原子写出（空表也保留表头行，文件仍在），
//!   另一方发现文件戳变化后按上次同步时的键与次数逐项求差：对方删掉的移除，对方新增、改过次数的合入（少了的跟着减，见 [`merge_synced_count`]），本地未落盘的新词保留。
//! - 全部清空（[`FrequencyLearner::clear_all`]）会删掉磁盘文件；哪张表的主文件不在了，就清空内存里的哪张表（含没落盘的）。
//!   各表分开判断：只少一个文件时，其余表不受影响。
//! - 读不到文件信息（权限、占用）不算文件不在，这次当它没变。

mod state;

pub(super) use state::{SyncState, TableSync};

use std::path::Path;

use foldhash::HashMap;
use qingjian_core::sentence::{UserNgram, merge_synced_count};
use qingjian_core::storage::{FileStamp, read_text_lossy};

use super::decay::{self, Decay};
use super::{FrequencyLearner, MAX_DEMOTION, data_lines, parse_counted_pair};
use state::{file_stamp_or, fp1, fp2, fp3, vanished};

impl FrequencyLearner {
    /// 检查磁盘文件是否被外部进程修改；若有改动，合并进内存并返回 `true`。
    pub fn sync_from_disk(&mut self) -> bool {
        let Some(path) = self.path.clone() else {
            return false;
        };
        // 后台那一批还没写完时基线是旧的，等写完再比
        if !self.collect_saved() {
            return false;
        }
        let mut changed = false;

        let now = file_stamp_or(&path, self.sync.counts.main_stamp);
        if vanished(self.sync.counts.main_stamp, now) {
            self.clear_counts();
            self.sync.counts = TableSync::default();
            changed = true;
        } else {
            changed |= self.sync_counts(&path, now);
        }

        let table = Self::words_path(&path);
        let now = file_stamp_or(&table, self.sync.words.main_stamp);
        if vanished(self.sync.words.main_stamp, now) {
            self.clear_words();
            self.sync.words = TableSync::default();
            changed = true;
        } else {
            changed |= self.sync_words(&table, now);
        }

        let table = Self::code_words_path(&path);
        let now = file_stamp_or(&table, self.sync.code_words.main_stamp);
        if vanished(self.sync.code_words.main_stamp, now) {
            self.code_words.clear();
            self.sync.code_words = TableSync::default();
            changed = true;
        } else {
            changed |= self.sync_code_words(&table, now);
        }

        let table = Self::ngram_path(&path);
        let now = file_stamp_or(&table, self.sync.ngram_stamp);
        if vanished(self.sync.ngram_stamp, now) {
            self.clear_ngram();
            self.sync.ngram_stamp = None;
            self.sync.ngram_pairs.clear();
            self.sync.ngram_triples.clear();
            changed = true;
        } else {
            changed |= self.sync_ngram(&table, now);
        }

        let table = Self::choices_path(&path);
        let now = file_stamp_or(&table, self.sync.choices.main_stamp);
        if vanished(self.sync.choices.main_stamp, now) {
            self.clear_choices();
            self.sync.choices = TableSync::default();
            changed = true;
        } else {
            changed |= self.sync_choices(&table, now);
        }

        let table = Self::english_path(&path);
        let now = file_stamp_or(&table, self.sync.english.main_stamp);
        if vanished(self.sync.english.main_stamp, now) {
            self.clear_english();
            self.sync.english = TableSync::default();
            changed = true;
        } else {
            changed |= self.sync_english(&table, now);
        }

        let table = Self::typos_path(&path);
        let now = file_stamp_or(&table, self.sync.typos.main_stamp);
        if vanished(self.sync.typos.main_stamp, now) {
            self.clear_typos();
            self.sync.typos = TableSync::default();
            changed = true;
        } else {
            changed |= self.sync_typos(&table, now);
        }

        let table = Self::demoted_path(&path);
        let now = file_stamp_or(&table, self.sync.demoted.main_stamp);
        if vanished(self.sync.demoted.main_stamp, now) {
            self.clear_demoted();
            self.sync.demoted = TableSync::default();
            changed = true;
        } else {
            changed |= self.sync_demoted(&table, now);
        }

        let table = Self::cloud_blocked_path(&path);
        let now = file_stamp_or(&table, self.sync.cloud_blocked.main_stamp);
        if vanished(self.sync.cloud_blocked.main_stamp, now) {
            self.clear_cloud_blocked();
            self.sync.cloud_blocked = TableSync::default();
            changed = true;
        } else {
            changed |= self.sync_cloud_blocked(&table, now);
        }

        changed
    }

    fn sync_counts(&mut self, path: &Path, main_now: FileStamp) -> bool {
        let days_path = Self::days_path(path);
        let days_now = file_stamp_or(&days_path, self.sync.counts.days_stamp);
        if main_now == self.sync.counts.main_stamp && days_now == self.sync.counts.days_stamp {
            return false;
        }
        let mut ext = FrequencyLearner::default();
        let mtime = decay::mtime_day(path);
        match read_text_lossy(path) {
            Ok(Some(source)) => {
                ext.load_counts(&source, mtime);
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "failed to reload user frequencies during sync");
                return false;
            }
        }
        if let Ok(Some(days)) = read_text_lossy(&days_path) {
            ext.load_days(&days);
        }
        let ext_keys: HashMap<u64, u32> =
            ext.counts.iter().map(|(k, d)| (fp1(k), d.count)).collect();
        let mut changed = false;
        self.counts.retain(|text, _| {
            let fp = fp1(text);
            let keep = !self.sync.counts.keys.contains_key(&fp) || ext_keys.contains_key(&fp);
            if !keep {
                changed = true;
            }
            keep
        });
        for (text, theirs) in ext.counts {
            let fp = fp1(&text);
            match self.counts.get_mut(&text) {
                Some(ours) => {
                    let count = merge_synced_count(
                        ours.count,
                        theirs.count,
                        self.sync.counts.keys.get(&fp).copied(),
                    );
                    let day = ours.last_used.max(theirs.last_used);
                    if count != ours.count || day != ours.last_used {
                        ours.count = count;
                        ours.last_used = day;
                        changed = true;
                    }
                }
                None if !self.sync.counts.keys.contains_key(&fp) => {
                    self.counts.insert(text, theirs);
                    changed = true;
                }
                None => {}
            }
        }
        self.sync.counts.main_stamp = main_now;
        self.sync.counts.days_stamp = days_now;
        self.sync.counts.keys = ext_keys;
        changed
    }

    fn sync_words(&mut self, path: &Path, main_now: FileStamp) -> bool {
        if main_now == self.sync.words.main_stamp {
            return false;
        }
        let mut ext = FrequencyLearner::default();
        match read_text_lossy(path) {
            Ok(Some(source)) => {
                ext.load_words(&source);
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "failed to reload user words during sync");
                return false;
            }
        }
        let ext_keys: HashMap<u64, u32> = ext.words.keys().map(|k| (fp1(k), 1)).collect();
        let mut changed = false;
        let before = self.words.len();
        self.words.retain(|text, _| {
            let fp = fp1(text);
            !self.sync.words.keys.contains_key(&fp) || ext_keys.contains_key(&fp)
        });
        self.auto_words.retain(|text| self.words.contains_key(text));
        if self.words.len() != before {
            changed = true;
        }
        for (text, pinyin) in ext.words {
            let fp = fp1(&text);
            let ext_auto = ext.auto_words.contains(&text);
            if self.words.contains_key(&text) {
                if !ext_auto && self.auto_words.remove(&text) {
                    changed = true;
                }
            } else if !self.sync.words.keys.contains_key(&fp) {
                self.words.insert(text.clone(), pinyin);
                if ext_auto {
                    self.auto_words.insert(text);
                }
                changed = true;
            }
        }
        if changed {
            self.rebuild_words();
        }
        self.sync.words.main_stamp = main_now;
        self.sync.words.keys = ext_keys;
        changed
    }

    fn sync_code_words(&mut self, path: &Path, main_now: FileStamp) -> bool {
        if main_now == self.sync.code_words.main_stamp {
            return false;
        }
        let mut ext = super::code_words::CodeWords::default();
        match read_text_lossy(path) {
            Ok(Some(source)) => {
                ext.load(&source);
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "failed to reload user code words during sync");
                return false;
            }
        }
        let ext_keys: HashMap<u64, u32> = ext.iter().map(|(s, t, _)| (fp2(s, t), 1)).collect();
        let mut changed = false;
        let to_remove: Vec<(String, String)> = self
            .code_words
            .iter()
            .filter(|(s, t, _)| {
                let fp = fp2(s, t);
                self.sync.code_words.keys.contains_key(&fp) && !ext_keys.contains_key(&fp)
            })
            .map(|(s, t, _)| (s.to_owned(), t.to_owned()))
            .collect();
        let was_dirty = self.code_words.dirty;
        for (scheme, text) in to_remove {
            self.code_words.remove(&scheme, &text);
            changed = true;
        }
        for (scheme, text, code) in ext.iter() {
            let fp = fp2(scheme, text);
            if self.code_words.get(scheme, text).is_none()
                && !self.sync.code_words.keys.contains_key(&fp)
            {
                self.code_words.learn(scheme, text, code);
                changed = true;
            }
        }
        if !was_dirty {
            self.code_words.dirty = false;
        }
        self.sync.code_words.main_stamp = main_now;
        self.sync.code_words.keys = ext_keys;
        changed
    }

    fn sync_ngram(&mut self, path: &Path, main_now: FileStamp) -> bool {
        if main_now == self.sync.ngram_stamp {
            return false;
        }
        let ext = match read_text_lossy(path) {
            Ok(Some(source)) => UserNgram::parse_lenient(&source).0,
            Ok(None) => UserNgram::default(),
            Err(error) => {
                tracing::warn!(%error, "failed to reload user n-gram during sync");
                return false;
            }
        };
        let changed = self.ngram.sync_external(
            &ext,
            &self.sync.ngram_pairs,
            &self.sync.ngram_triples,
            fp2,
            fp3,
        );
        let (pair_fps, triple_fps) = ext.fingerprints(fp2, fp3);
        self.sync.ngram_stamp = main_now;
        self.sync.ngram_pairs = pair_fps;
        self.sync.ngram_triples = triple_fps;
        changed
    }

    fn sync_choices(&mut self, path: &Path, main_now: FileStamp) -> bool {
        if main_now == self.sync.choices.main_stamp {
            return false;
        }
        let mut ext = FrequencyLearner::default();
        match read_text_lossy(path) {
            Ok(Some(source)) => {
                ext.load_choices(&source);
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "failed to reload user choices during sync");
                return false;
            }
        }
        let ext_keys: HashMap<u64, u32> = ext
            .choices
            .iter()
            .flat_map(|(i, ts)| ts.iter().map(move |(t, &n)| (fp2(i, t), n)))
            .collect();
        let mut changed = false;
        self.choices.retain(|input, texts| {
            texts.retain(|text, _| {
                let fp = fp2(input, text);
                let keep = !self.sync.choices.keys.contains_key(&fp) || ext_keys.contains_key(&fp);
                if !keep {
                    changed = true;
                }
                keep
            });
            !texts.is_empty()
        });
        for (input, texts) in ext.choices {
            for (text, count) in texts {
                let fp = fp2(&input, &text);
                let target = self.choices.entry(input.clone()).or_default();
                match target.get_mut(&text) {
                    Some(ours) => {
                        let merged = merge_synced_count(
                            *ours,
                            count,
                            self.sync.choices.keys.get(&fp).copied(),
                        );
                        if merged != *ours {
                            *ours = merged;
                            changed = true;
                        }
                    }
                    None if !self.sync.choices.keys.contains_key(&fp) => {
                        target.insert(text, count);
                        changed = true;
                    }
                    None => {}
                }
            }
        }
        self.sync.choices.main_stamp = main_now;
        self.sync.choices.keys = ext_keys;
        changed
    }

    fn sync_english(&mut self, path: &Path, main_now: FileStamp) -> bool {
        let days_path = Self::english_days_path(path);
        let days_now = file_stamp_or(&days_path, self.sync.english.days_stamp);
        if main_now == self.sync.english.main_stamp && days_now == self.sync.english.days_stamp {
            return false;
        }
        let mut ext = FrequencyLearner::default();
        let mtime = decay::mtime_day(path);
        match read_text_lossy(path) {
            Ok(Some(source)) => {
                ext.load_english(&source, mtime);
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "failed to reload user English words during sync");
                return false;
            }
        }
        if let Ok(Some(days)) = read_text_lossy(&days_path) {
            ext.load_english_days(&days);
        }
        let ext_keys: HashMap<u64, u32> = ext
            .english
            .iter()
            .map(|(k, (_, d))| (fp1(k), d.count))
            .collect();
        let mut changed = false;
        self.english.retain(|code, _| {
            let fp = fp1(code);
            let keep = !self.sync.english.keys.contains_key(&fp) || ext_keys.contains_key(&fp);
            if !keep {
                changed = true;
            }
            keep
        });
        for (code, (word, theirs)) in ext.english {
            let fp = fp1(&code);
            match self.english.get_mut(&code) {
                Some((ours_word, ours)) => {
                    if theirs.last_used > ours.last_used {
                        *ours_word = word;
                    }
                    let count = merge_synced_count(
                        ours.count,
                        theirs.count,
                        self.sync.english.keys.get(&fp).copied(),
                    );
                    let day = ours.last_used.max(theirs.last_used);
                    if count != ours.count || day != ours.last_used {
                        ours.count = count;
                        ours.last_used = day;
                        changed = true;
                    }
                }
                None if !self.sync.english.keys.contains_key(&fp) => {
                    self.english.insert(code, (word, theirs));
                    changed = true;
                }
                None => {}
            }
        }
        if changed {
            self.rebuild_english();
        }
        self.sync.english.main_stamp = main_now;
        self.sync.english.days_stamp = days_now;
        self.sync.english.keys = ext_keys;
        changed
    }

    fn sync_typos(&mut self, path: &Path, main_now: FileStamp) -> bool {
        let days_path = Self::typos_days_path(path);
        let days_now = file_stamp_or(&days_path, self.sync.typos.days_stamp);
        if main_now == self.sync.typos.main_stamp && days_now == self.sync.typos.days_stamp {
            return false;
        }
        let mut ext = FrequencyLearner::default();
        let mtime = decay::mtime_day(path);
        match read_text_lossy(path) {
            Ok(Some(source)) => {
                ext.load_typos(&source, mtime);
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "failed to reload user typos during sync");
                return false;
            }
        }
        if let Ok(Some(days)) = read_text_lossy(&days_path) {
            ext.load_typos_days(&days);
        }
        let ext_keys: HashMap<u64, u32> = ext
            .typos
            .iter()
            .flat_map(|(t, is)| is.iter().map(move |(i, d)| (fp2(t, i), d.count)))
            .collect();
        let mut changed = false;
        self.typos.retain(|typed, intended| {
            intended.retain(|syllable, _| {
                let fp = fp2(typed, syllable);
                let keep = !self.sync.typos.keys.contains_key(&fp) || ext_keys.contains_key(&fp);
                if !keep {
                    changed = true;
                }
                keep
            });
            !intended.is_empty()
        });
        for (typed, intended) in ext.typos {
            for (syllable, theirs) in intended {
                let fp = fp2(&typed, &syllable);
                let target = self.typos.entry(typed.clone()).or_default();
                match target.get_mut(&syllable) {
                    Some(ours) => {
                        let count = merge_synced_count(
                            ours.count,
                            theirs.count,
                            self.sync.typos.keys.get(&fp).copied(),
                        );
                        let day = ours.last_used.max(theirs.last_used);
                        if count != ours.count || day != ours.last_used {
                            ours.count = count;
                            ours.last_used = day;
                            changed = true;
                        }
                    }
                    None if !self.sync.typos.keys.contains_key(&fp) => {
                        target.insert(syllable, Decay::from_parts(theirs.count, theirs.last_used));
                        changed = true;
                    }
                    None => {}
                }
            }
        }
        self.sync.typos.main_stamp = main_now;
        self.sync.typos.days_stamp = days_now;
        self.sync.typos.keys = ext_keys;
        changed
    }

    fn sync_demoted(&mut self, path: &Path, main_now: FileStamp) -> bool {
        let days_path = Self::demoted_days_path(path);
        let days_now = file_stamp_or(&days_path, self.sync.demoted.days_stamp);
        if main_now == self.sync.demoted.main_stamp && days_now == self.sync.demoted.days_stamp {
            return false;
        }
        let mut ext = FrequencyLearner::default();
        match read_text_lossy(path) {
            Ok(Some(source)) => {
                for line in data_lines(&source) {
                    if let Some((input, text, count)) = parse_counted_pair(line)
                        && count > 0
                    {
                        ext.demoted
                            .entry(input.to_owned())
                            .or_default()
                            .insert(text.to_owned(), count.min(MAX_DEMOTION));
                    }
                }
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "failed to reload demoted words during sync");
                return false;
            }
        }
        if let Ok(Some(days)) = read_text_lossy(&days_path) {
            ext.load_demoted_days(&days);
        }
        let ext_keys: HashMap<u64, u32> = ext
            .demoted
            .iter()
            .flat_map(|(i, ts)| ts.iter().map(move |(t, &n)| (fp2(i, t), n)))
            .collect();
        let mut changed = false;
        self.demoted.retain(|input, texts| {
            texts.retain(|text, _| {
                let fp = fp2(input, text);
                let keep = !self.sync.demoted.keys.contains_key(&fp) || ext_keys.contains_key(&fp);
                if !keep {
                    self.demoted_days.remove(&(input.clone(), text.clone()));
                    changed = true;
                }
                keep
            });
            !texts.is_empty()
        });
        for (input, texts) in ext.demoted {
            for (text, count) in texts {
                let fp = fp2(&input, &text);
                let ext_day = ext
                    .demoted_days
                    .get(&(input.clone(), text.clone()))
                    .copied();
                let target = self.demoted.entry(input.clone()).or_default();
                match target.get_mut(&text) {
                    Some(ours) => {
                        let merged = merge_synced_count(
                            *ours,
                            count,
                            self.sync.demoted.keys.get(&fp).copied(),
                        );
                        if merged != *ours {
                            *ours = merged;
                            changed = true;
                        }
                        if let Some(day) = ext_day {
                            let entry = self
                                .demoted_days
                                .entry((input.clone(), text.clone()))
                                .or_insert(0);
                            if day > *entry {
                                *entry = day;
                                changed = true;
                            }
                        }
                    }
                    None if !self.sync.demoted.keys.contains_key(&fp) => {
                        target.insert(text.clone(), count);
                        if let Some(day) = ext_day {
                            self.demoted_days.insert((input.clone(), text.clone()), day);
                        }
                        changed = true;
                    }
                    None => {}
                }
            }
        }
        self.sync.demoted.main_stamp = main_now;
        self.sync.demoted.days_stamp = days_now;
        self.sync.demoted.keys = ext_keys;
        changed
    }

    fn sync_cloud_blocked(&mut self, path: &Path, main_now: FileStamp) -> bool {
        let days_path = Self::cloud_blocked_days_path(path);
        let days_now = file_stamp_or(&days_path, self.sync.cloud_blocked.days_stamp);
        if main_now == self.sync.cloud_blocked.main_stamp
            && days_now == self.sync.cloud_blocked.days_stamp
        {
            return false;
        }
        let mut ext = FrequencyLearner::default();
        match read_text_lossy(path) {
            Ok(Some(source)) => ext.load_cloud_blocked(&source),
            Ok(None) => {}
            Err(error) => {
                tracing::warn!(%error, "failed to reload cloud blocked list during sync");
                return false;
            }
        }
        if let Ok(Some(days)) = read_text_lossy(&days_path) {
            ext.load_cloud_blocked_days(&days);
        }
        let ext_keys: HashMap<u64, u32> = ext.cloud_blocked.iter().map(|k| (fp1(k), 1)).collect();
        let mut changed = false;
        self.cloud_blocked.retain(|text| {
            let fp = fp1(text);
            let keep =
                !self.sync.cloud_blocked.keys.contains_key(&fp) || ext_keys.contains_key(&fp);
            if !keep {
                self.cloud_blocked_days.remove(text);
                changed = true;
            }
            keep
        });
        for text in ext.cloud_blocked {
            let fp = fp1(&text);
            let ext_day = ext.cloud_blocked_days.get(&text).copied();
            if self.cloud_blocked.contains(&text) {
                if let Some(day) = ext_day {
                    let entry = self.cloud_blocked_days.entry(text).or_insert(0);
                    if day > *entry {
                        *entry = day;
                        changed = true;
                    }
                }
            } else if !self.sync.cloud_blocked.keys.contains_key(&fp) {
                self.cloud_blocked.insert(text.clone());
                if let Some(day) = ext_day {
                    self.cloud_blocked_days.insert(text, day);
                }
                changed = true;
            }
        }
        self.sync.cloud_blocked.main_stamp = main_now;
        self.sync.cloud_blocked.days_stamp = days_now;
        self.sync.cloud_blocked.keys = ext_keys;
        changed
    }
}
