//! 下载整个文件的安装包：几个地址先应答的先用，断了换一个从断开处接着下，边下边算 SHA-256，对上才改成正式文件名。
//! 与词库、模型不同，它不分块、没有清单，大小与校验值由调用方给（检查更新时来自签过名的索引）。

mod fetch;
#[cfg(test)]
mod tests;

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::shared::Shared;
use crate::{DownloadError, Notify, Stage, is_safe_name};

/// 安装包最多这么大：索引写错时不至于把磁盘写满。
const MAX_BYTES: u64 = 1024 * 1024 * 1024;

/// 一个安装包：叫什么、多大、校验值、从哪些地址能下。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    pub file: String,

    pub size: u64,

    /// 小写十六进制的 SHA-256。
    pub sha256: String,

    /// 内容相同的几个下载地址。
    pub urls: Vec<String>,
}

impl Package {
    /// 文件名能安全地拼进路径，大小、校验值、地址都齐。
    pub fn usable(&self) -> bool {
        is_safe_name(&self.file)
            && (1..=MAX_BYTES).contains(&self.size)
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
            && !self.urls.is_empty()
    }

    /// 下好的包在 `dir` 里的位置；没下或大小不对为 `None`。只看大小，运行前要再过 [`Self::verify`]。
    pub fn downloaded(&self, dir: &Path) -> Option<PathBuf> {
        if !self.usable() {
            return None;
        }
        let path = dir.join(&self.file);
        let metadata = std::fs::symlink_metadata(&path).ok()?;
        (metadata.is_file() && metadata.len() == self.size).then_some(path)
    }

    /// 重新核对下好的包：对不上就删掉并报错，对上返回它的位置。
    pub fn verify(&self, dir: &Path) -> Result<PathBuf, DownloadError> {
        let path = self
            .downloaded(dir)
            .ok_or_else(|| DownloadError::CantOpen(self.file.clone()))?;
        let cant_open = |error: std::io::Error| DownloadError::CantOpen(error.to_string());
        let mut file = File::open(&path).map_err(cant_open)?;
        let mut hasher = Sha256::new();
        let mut buffer = vec![0; 1024 * 1024];
        loop {
            match file.read(&mut buffer).map_err(cant_open)? {
                0 => break,
                read => hasher.update(&buffer[..read]),
            }
        }
        if !self.matches(&hasher.finalize()) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(self.mismatch());
        }
        Ok(path)
    }

    fn matches(&self, digest: &[u8]) -> bool {
        crate::fetch::hex(digest).eq_ignore_ascii_case(&self.sha256)
    }

    fn mismatch(&self) -> DownloadError {
        DownloadError::BadChecksum {
            name: self.file.clone(),
        }
    }
}

/// 一次安装包下载，跑在自己的线程里；丢掉它或 [`Self::cancel`] 就停。
pub struct PackageDownload {
    shared: Arc<Shared>,
}

impl PackageDownload {
    /// 下到 `dir`；这个目录归安装包专用，开始前会清空。
    pub fn start(
        package: Package,
        dir: PathBuf,
        notify: Option<Notify>,
    ) -> Result<Self, DownloadError> {
        let shared = Arc::new(Shared::new(notify));
        let worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("package-download".to_owned())
            .spawn(move || {
                let stage = match fetch::run(&package, &dir, &worker) {
                    Ok(()) => Stage::Done,
                    Err(error) => {
                        tracing::warn!(file = package.file, %error, "package not downloaded");
                        Stage::Failed(error)
                    }
                };
                worker.set(stage);
            })
            .map_err(|error| DownloadError::NoThread(error.to_string()))?;
        Ok(Self { shared })
    }

    /// 走到哪了；还没连上时是 0 / 0。
    pub fn stage(&self) -> Stage {
        self.shared
            .stage
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for PackageDownload {
    fn drop(&mut self) {
        self.cancel();
    }
}
