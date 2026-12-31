//! 后台写盘用的写法：写之前核对文件没被另一个进程改过，并记下每个文件写得怎么样。

use std::collections::HashMap;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::write_atomic;

/// 文件的修改时间与长度，靠它看出文件被另一个进程改过；不在或读不到为 `None`。
pub type FileStamp = Option<(SystemTime, u64)>;

pub fn file_stamp(path: &Path) -> FileStamp {
    let metadata = std::fs::metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// 一份数据怎么写进文件；两种都是原子写。
pub enum Output {
    /// 直接覆盖。
    Disk,

    /// 文件没被另一个进程改过才写。
    Guarded(GuardedFiles),
}

impl Output {
    pub fn write(
        &mut self,
        path: &Path,
        write: impl FnOnce(&mut dyn Write) -> io::Result<()>,
    ) -> io::Result<()> {
        let save = || write_atomic(path, |file| write(file));
        match self {
            Self::Disk => save(),
            Self::Guarded(files) => files.write(path, save),
        }
    }
}

/// 交给后台线程写的一批文件。
#[derive(Debug, Default)]
pub struct GuardedFiles {
    /// 内容所依据的那一刻各文件的样子。
    seen: HashMap<PathBuf, FileStamp>,

    /// 写成的文件写完后的样子。
    written: HashMap<PathBuf, FileStamp>,
}

impl GuardedFiles {
    /// 各文件最近一次读或写完时的样子。
    pub fn new(seen: impl IntoIterator<Item = (PathBuf, FileStamp)>) -> Self {
        Self {
            seen: seen.into_iter().collect(),
            written: HashMap::new(),
        }
    }

    /// 记下这些文件现在的样子。要在读它们之前调：读完再记，中间被改过就看不出来。
    pub fn observe(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        Self::new(paths.into_iter().map(|path| {
            let stamp = file_stamp(&path);
            (path, stamp)
        }))
    }

    fn write(&mut self, path: &Path, save: impl FnOnce() -> io::Result<()>) -> io::Result<()> {
        if self.seen.get(path) != Some(&file_stamp(path)) {
            return Err(io::Error::new(
                ErrorKind::ResourceBusy,
                "changed by another process",
            ));
        }
        save()?;
        self.written.insert(path.to_owned(), file_stamp(path));
        Ok(())
    }

    /// 写成了给写完后的样子，没写成为 `None`。
    pub fn written(&self, path: &Path) -> Option<FileStamp> {
        self.written.get(path).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_changed_by_another_process_is_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("qingjian-guarded-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (ours, theirs) = (dir.join("ours.tsv"), dir.join("theirs.tsv"));
        let mut out = Output::Guarded(GuardedFiles::observe([ours.clone(), theirs.clone()]));
        std::fs::write(&theirs, "from settings").unwrap();
        out.write(&ours, |file| file.write_all(b"new")).unwrap();
        assert!(out.write(&theirs, |file| file.write_all(b"new")).is_err());
        let Output::Guarded(files) = out else {
            unreachable!()
        };
        assert_eq!(files.written(&ours), Some(file_stamp(&ours)));
        assert_eq!(files.written(&theirs), None);
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "from settings");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
