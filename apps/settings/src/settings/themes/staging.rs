//! 导入时先解到主题目录里的临时目录，装好后撤掉自动清理；中途出错时 `Drop` 删掉它。

use std::fs;
use std::path::{Path, PathBuf};

use super::error::ImportError;

pub(super) struct Staging {
    path: PathBuf,

    /// 为真时 `Drop` 删掉目录；装好之后置假。
    armed: bool,
}

impl Staging {
    pub(super) fn new(path: PathBuf) -> Result<Self, ImportError> {
        fs::create_dir_all(&path).map_err(ImportError::Write)?;
        Ok(Self { path, armed: true })
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }

    pub(super) fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if self.armed {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
