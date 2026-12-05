//! 下完、核对过之后怎么装：模型是 tar.gz 里的一个目录，词库是一个 `.qjz`。中途失败都不动原来装着的。

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use qingjian_format::{Kind, qjz};

use crate::DownloadError;
use crate::path::is_safe_rel_path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// 模型：压缩包里的 `archive_dir` 整个换进下载目录（`downloads/`）下的 `install_dir`（与输入法读的位置一致）。
    Archive {
        archive_dir: String,

        install_dir: String,
    },

    /// 词库：`.qjz` 解成下载目录（`downloads/`）下的 `dest`（相对路径，如 `dicts/domain-medicine.qj`），解出来要是 `kind`。
    Qjz { dest: String, kind: Kind },
}

impl Install {
    /// 装到的目录的上一级：下载的临时目录放这里。
    pub(crate) fn parent(&self, downloads: &Path) -> PathBuf {
        let target = self.target(downloads);
        target.parent().map_or(target.clone(), Path::to_path_buf)
    }

    /// 清单里的相对路径先校验再拼：`install_dir` 与 `archive_dir` 都来自远端 `index.json`，
    /// 带 `..` 或绝对路径时会落到下载目录外面（`run` 会先建父目录、再换名字）。
    pub(crate) fn check(&self) -> Result<(), DownloadError> {
        let (archive_dir, install_dir) = match self {
            Self::Archive {
                archive_dir,
                install_dir,
            } => (Some(archive_dir.as_str()), install_dir.as_str()),
            Self::Qjz { dest, .. } => (None, dest.as_str()),
        };
        let unsafe_path =
            !is_safe_rel_path(install_dir) || archive_dir.is_some_and(|dir| !is_safe_rel_path(dir));
        if unsafe_path {
            return Err(DownloadError::BadManifest(
                "index points outside the download directory".to_owned(),
            ));
        }
        Ok(())
    }

    fn target(&self, downloads: &Path) -> PathBuf {
        match self {
            Self::Archive { install_dir, .. } => downloads.join(install_dir),
            Self::Qjz { dest, .. } => downloads.join(dest),
        }
    }

    /// 把下好的 `archive` 装进下载目录；`work` 是这次下载的临时目录。
    pub(crate) fn run(
        &self,
        archive: &Path,
        work: &Path,
        downloads: &Path,
    ) -> Result<(), DownloadError> {
        self.check()?;
        let target = self.target(downloads);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| DownloadError::CantCreateInstallDir(error.to_string()))?;
        }
        match self {
            Self::Archive { archive_dir, .. } => {
                unpack_archive(archive, archive_dir, work, &target)
            }
            // unpack 先写旁边的 .qj.part、校验过种类才改名换上
            Self::Qjz { kind, .. } => qjz::unpack(archive, &target, *kind)
                .map(|_| ())
                .map_err(|error| DownloadError::UnpackFailed(error.to_string())),
        }
    }
}

/// 解到临时目录，再把旧的模型目录换掉。
fn unpack_archive(
    archive: &Path,
    archive_dir: &str,
    work: &Path,
    target: &Path,
) -> Result<(), DownloadError> {
    let extracted = work.join("extracted");
    let file = File::open(archive).map_err(|error| DownloadError::CantOpen(error.to_string()))?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(BufReader::new(file)));
    // unpack 不放行绝对路径与 `..`，解不出包外
    tar.unpack(&extracted)
        .map_err(|error| DownloadError::UnpackFailed(error.to_string()))?;
    let source = extracted.join(archive_dir);
    if !source.is_dir() {
        return Err(DownloadError::NoArchiveDir);
    }
    let old = work.join("old");
    if target.exists() {
        std::fs::rename(target, &old)
            .map_err(|error| DownloadError::CantMoveOld(error.to_string()))?;
    }
    if let Err(error) = std::fs::rename(&source, target) {
        let _ = std::fs::rename(&old, target);
        return Err(DownloadError::CantInstall(error.to_string()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn qjz(dest: &str) -> Install {
        Install::Qjz {
            dest: dest.to_owned(),
            kind: Kind::Dictionary,
        }
    }

    #[test]
    fn only_plain_relative_paths_are_installed() {
        assert!(qjz("dicts/domain-medicine.qj").check().is_ok());
        assert!(qjz("glossaries/glossary-ja.qj").check().is_ok());
        for bad in [
            "dicts/../../evil.qj",
            "../evil.qj",
            "/etc/passwd",
            "dicts//x.qj",
            "C:/Windows/evil.qj",
        ] {
            assert!(qjz(bad).check().is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn model_archive_directory_is_checked_too() {
        let good = Install::Archive {
            archive_dir: "zhiyi-onnx".to_owned(),
            install_dir: "models/zhiyi-onnx".to_owned(),
        };
        assert!(good.check().is_ok());
        let escapes = [
            Install::Archive {
                archive_dir: "../../..".to_owned(),
                install_dir: "models/zhiyi-onnx".to_owned(),
            },
            Install::Archive {
                archive_dir: "zhiyi-onnx".to_owned(),
                install_dir: "../../Documents".to_owned(),
            },
        ];
        for install in escapes {
            assert!(install.check().is_err());
        }
    }
}
