//! 上次与磁盘同步时的样子：各表文件的戳与各键的次数，下次同步拿它判断对方改了什么。

use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::io::ErrorKind;
use std::path::Path;
use std::time::SystemTime;

use foldhash::HashMap;

use crate::frequency_learner::FrequencyLearner;

pub(super) type FileStamp = Option<(SystemTime, u64)>;

#[derive(Debug, Default)]
pub(super) struct TableSync {
    pub(super) main_stamp: FileStamp,

    pub(super) days_stamp: FileStamp,

    /// 上次同步时各键的次数（没有次数的表记 1），键是指纹。
    pub(super) keys: HashMap<u64, u32>,
}

#[derive(Debug, Default)]
pub(in crate::frequency_learner) struct SyncState {
    pub(super) counts: TableSync,

    pub(super) words: TableSync,

    pub(super) code_words: TableSync,

    pub(super) ngram_stamp: FileStamp,

    pub(super) ngram_pairs: HashMap<u64, u32>,

    pub(super) ngram_triples: HashMap<u64, u32>,

    pub(super) choices: TableSync,

    pub(super) english: TableSync,

    pub(super) typos: TableSync,

    pub(super) demoted: TableSync,

    pub(super) cloud_blocked: TableSync,
}

/// 文件不在为 `None`；别的原因读不到时给 `known`，当它没变。
pub(super) fn file_stamp_or(path: &Path, known: FileStamp) -> FileStamp {
    match std::fs::metadata(path).and_then(|meta| Ok((meta.modified()?, meta.len()))) {
        Ok(stamp) => Some(stamp),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(_) => known,
    }
}

pub(super) fn file_stamp(path: &Path) -> FileStamp {
    file_stamp_or(path, None)
}

/// 原来有、现在不在了。
pub(super) fn vanished(known: FileStamp, now: FileStamp) -> bool {
    known.is_some() && now.is_none()
}

pub(super) fn fp1(a: &str) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one(a)
}

pub(super) fn fp2(a: &str, b: &str) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one((a, b))
}

pub(super) fn fp3(a: &str, b: &str, c: &str) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one((a, b, c))
}

impl FrequencyLearner {
    /// 记录当前磁盘文件戳与内存各表键指纹，作为后续增量同步的基线。
    pub(in crate::frequency_learner) fn capture_sync(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        self.sync.counts = TableSync {
            main_stamp: file_stamp(&path),
            days_stamp: file_stamp(&Self::days_path(&path)),
            keys: self.counts.iter().map(|(k, d)| (fp1(k), d.count)).collect(),
        };
        let words_path = Self::words_path(&path);
        self.sync.words = TableSync {
            main_stamp: file_stamp(&words_path),
            days_stamp: None,
            keys: self.words.keys().map(|k| (fp1(k), 1)).collect(),
        };
        let code_path = path.with_file_name("user-code-words.tsv");
        self.sync.code_words = TableSync {
            main_stamp: file_stamp(&code_path),
            days_stamp: None,
            keys: self
                .code_words
                .iter()
                .map(|(s, t, _)| (fp2(s, t), 1))
                .collect(),
        };
        let ngram_path = Self::ngram_path(&path);
        let (pair_fps, triple_fps) = self.ngram.fingerprints(fp2, fp3);
        self.sync.ngram_stamp = file_stamp(&ngram_path);
        self.sync.ngram_pairs = pair_fps;
        self.sync.ngram_triples = triple_fps;

        let choices_path = Self::choices_path(&path);
        self.sync.choices = TableSync {
            main_stamp: file_stamp(&choices_path),
            days_stamp: None,
            keys: self
                .choices
                .iter()
                .flat_map(|(i, ts)| ts.iter().map(move |(t, &n)| (fp2(i, t), n)))
                .collect(),
        };
        let english_path = Self::english_path(&path);
        self.sync.english = TableSync {
            main_stamp: file_stamp(&english_path),
            days_stamp: file_stamp(&Self::english_days_path(&path)),
            keys: self
                .english
                .iter()
                .map(|(k, (_, d))| (fp1(k), d.count))
                .collect(),
        };
        let typos_path = Self::typos_path(&path);
        self.sync.typos = TableSync {
            main_stamp: file_stamp(&typos_path),
            days_stamp: file_stamp(&Self::typos_days_path(&path)),
            keys: self
                .typos
                .iter()
                .flat_map(|(t, is)| is.iter().map(move |(i, d)| (fp2(t, i), d.count)))
                .collect(),
        };
        let demoted_path = Self::demoted_path(&path);
        self.sync.demoted = TableSync {
            main_stamp: file_stamp(&demoted_path),
            days_stamp: file_stamp(&Self::demoted_days_path(&path)),
            keys: self
                .demoted
                .iter()
                .flat_map(|(i, ts)| ts.iter().map(move |(t, &n)| (fp2(i, t), n)))
                .collect(),
        };
        let cloud_path = Self::cloud_blocked_path(&path);
        self.sync.cloud_blocked = TableSync {
            main_stamp: file_stamp(&cloud_path),
            days_stamp: file_stamp(&Self::cloud_blocked_days_path(&path)),
            keys: self.cloud_blocked.iter().map(|k| (fp1(k), 1)).collect(),
        };
    }
}
