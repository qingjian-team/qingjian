//! 上次与磁盘同步时的样子：各表文件的戳与各键的次数，下次同步拿它判断对方改了什么。

use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
use std::io::ErrorKind;
use std::path::Path;

use foldhash::HashMap;
use qingjian_core::storage::{FileStamp, file_stamp};

use crate::frequency_learner::FrequencyLearner;

#[derive(Debug, Default)]
pub(in crate::frequency_learner) struct TableSync {
    pub(in crate::frequency_learner) main_stamp: FileStamp,

    pub(in crate::frequency_learner) days_stamp: FileStamp,

    /// 上次同步时各键的次数（没有次数的表记 1），键是指纹。
    pub(in crate::frequency_learner) keys: HashMap<u64, u32>,
}

#[derive(Debug, Default)]
pub(in crate::frequency_learner) struct SyncState {
    pub(in crate::frequency_learner) counts: TableSync,

    pub(in crate::frequency_learner) words: TableSync,

    pub(in crate::frequency_learner) code_words: TableSync,

    pub(in crate::frequency_learner) ngram_stamp: FileStamp,

    pub(in crate::frequency_learner) ngram_pairs: HashMap<u64, u32>,

    pub(in crate::frequency_learner) ngram_triples: HashMap<u64, u32>,

    pub(in crate::frequency_learner) choices: TableSync,

    pub(in crate::frequency_learner) english: TableSync,

    pub(in crate::frequency_learner) typos: TableSync,

    pub(in crate::frequency_learner) demoted: TableSync,

    pub(in crate::frequency_learner) cloud_blocked: TableSync,
}

/// 文件不在为 `None`；别的原因读不到时给 `known`，当它没变。
pub(super) fn file_stamp_or(path: &Path, known: FileStamp) -> FileStamp {
    match std::fs::metadata(path).and_then(|meta| Ok((meta.modified()?, meta.len()))) {
        Ok(stamp) => Some(stamp),
        Err(error) if error.kind() == ErrorKind::NotFound => None,
        Err(_) => known,
    }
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
        if let Some(path) = &self.path {
            self.sync = self.snapshot(path);
        }
    }

    /// 内存各表现在的键与次数，连同磁盘文件现在的戳。
    pub(in crate::frequency_learner) fn snapshot(&self, path: &Path) -> SyncState {
        let (ngram_pairs, ngram_triples) = self.ngram.fingerprints(fp2, fp3);
        SyncState {
            counts: TableSync {
                main_stamp: file_stamp(path),
                days_stamp: file_stamp(&Self::days_path(path)),
                keys: self.counts.iter().map(|(k, d)| (fp1(k), d.count)).collect(),
            },
            words: TableSync {
                main_stamp: file_stamp(&Self::words_path(path)),
                days_stamp: None,
                keys: self.words.keys().map(|k| (fp1(k), 1)).collect(),
            },
            code_words: TableSync {
                main_stamp: file_stamp(&Self::code_words_path(path)),
                days_stamp: None,
                keys: self
                    .code_words
                    .iter()
                    .map(|(s, t, _)| (fp2(s, t), 1))
                    .collect(),
            },
            ngram_stamp: file_stamp(&Self::ngram_path(path)),
            ngram_pairs,
            ngram_triples,

            choices: TableSync {
                main_stamp: file_stamp(&Self::choices_path(path)),
                days_stamp: None,
                keys: self
                    .choices
                    .iter()
                    .flat_map(|(i, ts)| ts.iter().map(move |(t, &n)| (fp2(i, t), n)))
                    .collect(),
            },
            english: TableSync {
                main_stamp: file_stamp(&Self::english_path(path)),
                days_stamp: file_stamp(&Self::english_days_path(path)),
                keys: self
                    .english
                    .iter()
                    .map(|(k, (_, d))| (fp1(k), d.count))
                    .collect(),
            },
            typos: TableSync {
                main_stamp: file_stamp(&Self::typos_path(path)),
                days_stamp: file_stamp(&Self::typos_days_path(path)),
                keys: self
                    .typos
                    .iter()
                    .flat_map(|(t, is)| is.iter().map(move |(i, d)| (fp2(t, i), d.count)))
                    .collect(),
            },
            demoted: TableSync {
                main_stamp: file_stamp(&Self::demoted_path(path)),
                days_stamp: file_stamp(&Self::demoted_days_path(path)),
                keys: self
                    .demoted
                    .iter()
                    .flat_map(|(i, ts)| ts.iter().map(move |(t, &n)| (fp2(i, t), n)))
                    .collect(),
            },
            cloud_blocked: TableSync {
                main_stamp: file_stamp(&Self::cloud_blocked_path(path)),
                days_stamp: file_stamp(&Self::cloud_blocked_days_path(path)),
                keys: self.cloud_blocked.iter().map(|k| (fp1(k), 1)).collect(),
            },
        }
    }
}
