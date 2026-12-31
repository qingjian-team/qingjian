//! 把改过的表写回磁盘：当场写，或交给后台线程（[`FrequencyLearner::save_in_background`]）。
//!
//! 后台写时原线程只复制一份改过的表，排序、算指纹、写文件都在后台，同一时间只有一批。写成的表才换上新基线，
//! 没写成的标回未保存，下次先与磁盘合并再写；这一批没收完之前不看磁盘，免得把自己刚写的当成另一个进程改的。

use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use qingjian_core::storage::{FileStamp, GuardedFiles, Output};

use super::sync::{SyncState, TableSync};
use super::{FrequencyLearner, LearningError};

/// 正在后台写的一批。
#[derive(Debug)]
pub(super) struct Saving {
    /// 这一批里的文件，没结果的当没写成。
    files: Vec<PathBuf>,

    /// 写得怎么样，和写成之后的同步基线。
    thread: JoinHandle<(GuardedFiles, SyncState)>,
}

/// 一批里各文件写得怎么样。
struct Written {
    files: Vec<PathBuf>,

    saved: GuardedFiles,
}

impl Written {
    /// 这一批没有它为 `None`；没写成是 `Some(Err)`。
    fn stamp(&self, path: &Path) -> Option<Result<FileStamp, ()>> {
        self.files.iter().find(|file| *file == path)?;
        Some(self.saved.written(path).ok_or(()))
    }

    /// 写成的部分换上新基线；返回这张表要不要重写。
    fn settle(
        &self,
        ours: &mut TableSync,
        baseline: TableSync,
        main: &Path,
        days: Option<&Path>,
    ) -> bool {
        let mut again = false;
        match self.stamp(main) {
            Some(Ok(stamp)) => {
                ours.main_stamp = stamp;
                ours.keys = baseline.keys;
            }
            Some(Err(())) => again = true,
            None => {}
        }
        match days.and_then(|days| self.stamp(days)) {
            Some(Ok(stamp)) => ours.days_stamp = stamp,
            Some(Err(())) => again = true,
            None => {}
        }
        again
    }
}

impl FrequencyLearner {
    /// 落盘交给后台线程；退出前要调 `finish` 等写完。
    pub fn save_in_background(mut self) -> Self {
        self.background = true;
        self
    }

    pub(super) fn save_changes(&mut self) {
        if !self.collect_saved() {
            return;
        }
        if !self.background {
            self.write_now();
            return;
        }
        let Some(path) = &self.path else {
            return;
        };
        let seen = GuardedFiles::observe(Self::files(path));
        self.sync_from_disk();
        self.tick();
        let (copy, files) = self.take_unsaved();
        if !files.is_empty() {
            self.save_copy(copy, files, seen);
        }
    }

    /// 复制改过的表，连同它们的文件；标记随即清掉，之后的改动算下一批。
    fn take_unsaved(&mut self) -> (Self, Vec<PathBuf>) {
        let mut copy = Self {
            path: self.path.clone(),
            half_life_days: self.half_life_days,
            today: self.today.clone(),
            ..Self::default()
        };
        let mut files = Vec::new();
        let Some(path) = &self.path else {
            return (copy, files);
        };
        if std::mem::take(&mut self.dirty) {
            copy.dirty = true;
            copy.counts = self.counts.clone();
            files.extend([path.clone(), Self::days_path(path)]);
        }
        if self.code_words.dirty {
            copy.code_words = self.code_words.take_unsaved();
            files.push(Self::code_words_path(path));
        }
        if std::mem::take(&mut self.words_dirty) {
            copy.words_dirty = true;
            copy.words = self.words.clone();
            copy.auto_words = self.auto_words.clone();
            files.push(Self::words_path(path));
        }
        if std::mem::take(&mut self.english_dirty) {
            copy.english_dirty = true;
            copy.english = self.english.clone();
            files.extend([Self::english_path(path), Self::english_days_path(path)]);
        }
        if std::mem::take(&mut self.ngram_dirty) {
            copy.ngram_dirty = true;
            copy.ngram = self.ngram.clone();
            files.push(Self::ngram_path(path));
        }
        if std::mem::take(&mut self.choices_dirty) {
            copy.choices_dirty = true;
            copy.choices = self.choices.clone();
            files.push(Self::choices_path(path));
        }
        if std::mem::take(&mut self.demoted_dirty) {
            copy.demoted_dirty = true;
            copy.demoted = self.demoted.clone();
            copy.demoted_days = self.demoted_days.clone();
            files.extend([Self::demoted_path(path), Self::demoted_days_path(path)]);
        }
        if std::mem::take(&mut self.cloud_blocked_dirty) {
            copy.cloud_blocked_dirty = true;
            copy.cloud_blocked = self.cloud_blocked.clone();
            copy.cloud_blocked_days = self.cloud_blocked_days.clone();
            files.extend([
                Self::cloud_blocked_path(path),
                Self::cloud_blocked_days_path(path),
            ]);
        }
        if std::mem::take(&mut self.typos_dirty) {
            copy.typos_dirty = true;
            copy.typos = self.typos.clone();
            files.extend([Self::typos_path(path), Self::typos_days_path(path)]);
        }
        (copy, files)
    }

    /// `seen` 是合并磁盘改动之前各文件的样子，写之前对不上就不写。
    fn save_copy(&mut self, mut copy: Self, files: Vec<PathBuf>, seen: GuardedFiles) {
        let mut out = Output::Guarded(seen);
        let started = std::thread::Builder::new()
            .name("learning-save".to_owned())
            .spawn(move || {
                copy.write_tables(&mut out);
                let baseline = copy
                    .path
                    .as_deref()
                    .map(|path| copy.snapshot(path))
                    .unwrap_or_default();
                match out {
                    Output::Guarded(saved) => (saved, baseline),
                    Output::Disk => Default::default(),
                }
            });
        match started {
            Ok(thread) => self.saving = Some(Saving { files, thread }),
            Err(error) => {
                tracing::warn!(%error, "learning data not saved, no thread");
                self.settle(files, GuardedFiles::default(), SyncState::default());
            }
        }
    }

    /// 等后台那一批写完，再把剩下的当场写完。
    pub(super) fn save_and_wait(&mut self) {
        if let Some(saving) = self.saving.take() {
            self.receive(saving);
        }
        self.write_now();
    }

    /// 后台那一批写完了就收下结果；还在写返回 `false`。
    pub(super) fn collect_saved(&mut self) -> bool {
        match self.saving.take() {
            Some(saving) if !saving.thread.is_finished() => {
                self.saving = Some(saving);
                false
            }
            Some(saving) => {
                self.receive(saving);
                true
            }
            None => true,
        }
    }

    /// 写盘线程崩了就当一个都没写成。
    fn receive(&mut self, saving: Saving) {
        let (saved, baseline) = saving.thread.join().unwrap_or_default();
        self.settle(saving.files, saved, baseline);
    }

    fn settle(&mut self, files: Vec<PathBuf>, saved: GuardedFiles, mut baseline: SyncState) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let written = Written { files, saved };
        let sync = &mut self.sync;
        self.dirty |= written.settle(
            &mut sync.counts,
            std::mem::take(&mut baseline.counts),
            &path,
            Some(&Self::days_path(&path)),
        );
        self.words_dirty |= written.settle(
            &mut sync.words,
            std::mem::take(&mut baseline.words),
            &Self::words_path(&path),
            None,
        );
        self.code_words.dirty |= written.settle(
            &mut sync.code_words,
            std::mem::take(&mut baseline.code_words),
            &Self::code_words_path(&path),
            None,
        );
        self.choices_dirty |= written.settle(
            &mut sync.choices,
            std::mem::take(&mut baseline.choices),
            &Self::choices_path(&path),
            None,
        );
        self.english_dirty |= written.settle(
            &mut sync.english,
            std::mem::take(&mut baseline.english),
            &Self::english_path(&path),
            Some(&Self::english_days_path(&path)),
        );
        self.typos_dirty |= written.settle(
            &mut sync.typos,
            std::mem::take(&mut baseline.typos),
            &Self::typos_path(&path),
            Some(&Self::typos_days_path(&path)),
        );
        self.demoted_dirty |= written.settle(
            &mut sync.demoted,
            std::mem::take(&mut baseline.demoted),
            &Self::demoted_path(&path),
            Some(&Self::demoted_days_path(&path)),
        );
        self.cloud_blocked_dirty |= written.settle(
            &mut sync.cloud_blocked,
            std::mem::take(&mut baseline.cloud_blocked),
            &Self::cloud_blocked_path(&path),
            Some(&Self::cloud_blocked_days_path(&path)),
        );
        match written.stamp(&Self::ngram_path(&path)) {
            Some(Ok(stamp)) => {
                sync.ngram_stamp = stamp;
                sync.ngram_pairs = baseline.ngram_pairs;
                sync.ngram_triples = baseline.ngram_triples;
            }
            Some(Err(())) => self.ngram_dirty = true,
            None => {}
        }
    }

    /// 当场写出改过的表。
    fn write_now(&mut self) {
        self.sync_from_disk();
        self.tick();
        self.write_tables(&mut Output::Disk);
        // 有没存上的就不更新基线：基线说「已同步」而磁盘上没有，下次同步会当成对方删的
        if !self.has_unsaved() {
            self.capture_sync();
        }
    }

    /// 写出改过的表；一张没写成不影响别的。
    fn write_tables(&mut self, out: &mut Output) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if self.dirty {
            let result = self.save_counts_to(&path, out);
            report(&path, self.counts.len(), result);
        }
        if self.code_words.dirty {
            let path = Self::code_words_path(&path);
            let result = self.code_words.save(&path, out);
            report(&path, self.code_words.iter().count(), result);
        }
        if self.words_dirty {
            let path = Self::words_path(&path);
            let result = self.save_words_to(&path, out);
            report(&path, self.words.len(), result);
        }
        if self.english_dirty {
            let path = Self::english_path(&path);
            let result = self.save_english_to(&path, out);
            report(&path, self.english.len(), result);
        }
        if self.ngram_dirty {
            let path = Self::ngram_path(&path);
            let result = self.save_ngram_to(&path, out);
            report(&path, self.ngram.transition_count(), result);
        }
        if self.choices_dirty {
            let path = Self::choices_path(&path);
            let result = self.save_choices_to(&path, out);
            report(&path, self.choice_count(), result);
        }
        if self.demoted_dirty {
            let path = Self::demoted_path(&path);
            let result = self.save_demoted_to(&path, out);
            report(&path, self.demoted_count(), result);
        }
        if self.cloud_blocked_dirty {
            let path = Self::cloud_blocked_path(&path);
            let result = self.save_cloud_blocked_to(&path, out);
            report(&path, self.cloud_blocked_count(), result);
        }
        if self.typos_dirty {
            let path = Self::typos_path(&path);
            let result = self.save_typos_to(&path, out);
            report(&path, self.typo_count_total(), result);
        }
    }
}

fn report(path: &Path, entries: usize, result: Result<(), LearningError>) {
    match result {
        Ok(()) => tracing::info!(path = %path.display(), entries, "learning data saved"),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "learning data not saved, will retry");
        }
    }
}

#[cfg(test)]
mod tests {
    use qingjian_core::Learner;

    use super::*;
    use crate::frequency_learner::tests::candidate;

    fn learner(name: &str) -> (PathBuf, FrequencyLearner) {
        let dir =
            std::env::temp_dir().join(format!("qingjian-saving-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("user.tsv");
        let learner = FrequencyLearner::from_path(&path)
            .unwrap()
            .save_in_background();
        (path, learner)
    }

    fn count(path: &Path, text: &str) -> Option<u32> {
        let learner = FrequencyLearner::from_path(path).unwrap();
        learner.counts.get(text).map(|entry| entry.count)
    }

    #[test]
    fn choices_made_while_saving_are_kept_and_counted_once() {
        let (path, mut learner) = learner("meanwhile");
        learner.record(&candidate("你好"));
        let (copy, files) = learner.take_unsaved();
        let seen = GuardedFiles::observe(files.clone());
        learner.record(&candidate("你好"));
        learner.record(&candidate("开发"));
        learner.save_copy(copy, files, seen);
        learner.finish();
        assert_eq!(count(&path, "你好"), Some(2));
        assert_eq!(count(&path, "开发"), Some(1));
        assert!(!learner.has_unsaved());
        // 自己刚写的不当成别的进程改的
        assert!(!learner.sync_from_disk());
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_deletion_in_settings_survives_a_save_already_under_way() {
        let (path, mut learner) = learner("settings");
        learner.record(&candidate("删掉"));
        learner.record(&candidate("留着"));
        learner.finish();

        learner.record(&candidate("留着"));
        let (copy, files) = learner.take_unsaved();
        let seen = GuardedFiles::observe(files.clone());
        let mut settings = FrequencyLearner::from_path(&path).unwrap();
        settings.counts.remove("删掉");
        settings.dirty = true;
        settings.flush();
        learner.save_copy(copy, files, seen);
        learner.finish();

        assert_eq!(count(&path, "删掉"), None);
        assert_eq!(count(&path, "留着"), Some(2));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn clearing_in_settings_is_not_undone_by_a_save_already_under_way() {
        let (path, mut learner) = learner("cleared");
        learner.record(&candidate("你好"));
        learner.finish();

        learner.record(&candidate("你好"));
        let (copy, files) = learner.take_unsaved();
        let seen = GuardedFiles::observe(files.clone());
        FrequencyLearner::from_path(&path)
            .unwrap()
            .clear_all()
            .unwrap();
        learner.save_copy(copy, files, seen);
        learner.finish();
        assert_eq!(count(&path, "你好"), None);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_failed_save_is_retried() {
        let (path, mut learner) = learner("retry");
        learner.record(&candidate("你好"));
        let (_, files) = learner.take_unsaved();
        assert!(!learner.dirty);
        // 写盘线程崩了：一个结果都没有
        learner.settle(files, GuardedFiles::default(), SyncState::default());
        assert!(learner.dirty);
        learner.finish();
        assert_eq!(count(&path, "你好"), Some(1));
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
