//! 用户目录里词库、码表、方案与释义表这些文件的名单和戳：跟上次扫描时一样，清单就不用重扫（重扫要打开每一本）。

use std::path::{Path, PathBuf};

use crate::system::file_stamp::{FileStamp, file_stamp};
use crate::system::paths;

/// 方案放在 `schemes/<方案>/` 下，再深没有要读的东西。
const MAX_DEPTH: usize = 3;

/// 随包的文件在程序开着时不变，不看。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    files: Vec<(PathBuf, FileStamp)>,

    /// 内置几本的名字按界面语言写。
    locale: &'static str,
}

impl Snapshot {
    pub(super) fn take() -> Self {
        let mut files = Vec::new();
        if let Some(dirs) = paths::user_dirs() {
            collect(&dirs.custom(), 0, &mut files);
            collect(&dirs.downloads(), 0, &mut files);
        }
        files.sort();
        Self {
            files,
            locale: bamboo_slip_i18n::locale(),
        }
    }
}

fn collect(dir: &Path, depth: usize, files: &mut Vec<(PathBuf, FileStamp)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            let stamp = file_stamp(&path);
            files.push((path, stamp));
        } else if depth < MAX_DEPTH && entry.file_name() != "removed" {
            collect(&path, depth + 1, files);
        }
    }
}
