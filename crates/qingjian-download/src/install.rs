//! 下完、核对过之后怎么装：模型是 tar.gz 里的一个目录，词库是一个 `.qjz`，主题包原样放好、由使用方解开。中途失败都不动原来装着的。

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use qingjian_format::{Kind, qjz};

use crate::DownloadError;
use crate::path::is_safe_rel_path;

/// 模型目录里记录已安装 Release 标签的文件名；旧版未写入该文件时视为待更新。
pub const RELEASE_TAG_FILE: &str = ".release-tag";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Install {
    /// 模型：压缩包里的 `archive_dir` 整个换进下载目录（`downloads/`）下的 `install_dir`（与输入法读的位置一致）。
    Archive {
        archive_dir: String,

        install_dir: String,
    },

    /// 词库：`.qjz` 解成下载目录（`downloads/`）下的 `dest`（相对路径，如 `dicts/domain-medicine.qj`），解出来要是 `kind`。
    Qjz { dest: String, kind: Kind },

    /// 主题包：核对过的文件原样放到下载目录下的 `dest`。解包要校验主题内容，由使用方做，这里不认识主题格式。
    File { dest: String },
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
            Self::Qjz { dest, .. } | Self::File { dest } => (None, dest.as_str()),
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
            Self::Qjz { dest, .. } | Self::File { dest } => downloads.join(dest),
        }
    }

    /// 把下好的 `archive` 装进下载目录；`work` 是这次下载的临时目录，`tag` 记进模型目录用于判断是否有更新。
    pub(crate) fn run(
        &self,
        archive: &Path,
        work: &Path,
        downloads: &Path,
        tag: &str,
    ) -> Result<(), DownloadError> {
        self.check()?;
        let target = self.target(downloads);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| DownloadError::CantCreateInstallDir(error.to_string()))?;
        }
        match self {
            Self::Archive { archive_dir, .. } => {
                unpack_archive(archive, archive_dir, work, &target, tag)
            }
            // unpack 先写旁边的 .qj.part、校验过种类才改名换上
            Self::Qjz { kind, .. } => qjz::unpack(archive, &target, *kind)
                .map(|_| ())
                .map_err(|error| DownloadError::UnpackFailed(error.to_string())),
            Self::File { .. } => std::fs::rename(archive, &target)
                .map_err(|error| DownloadError::CantInstall(error.to_string())),
        }
    }
}

/// 解到临时目录，写入 Release 标签后再把旧的模型目录换掉。
fn unpack_archive(
    archive: &Path,
    archive_dir: &str,
    work: &Path,
    target: &Path,
    tag: &str,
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
    std::fs::write(source.join(RELEASE_TAG_FILE), tag)
        .map_err(|error| DownloadError::CantWrite(error.to_string()))?;
    let old = work.join("old");
    if target.exists() {
        rename_dir(target, &old).map_err(|error| DownloadError::CantMoveOld(error.to_string()))?;
    }
    if let Err(error) = std::fs::rename(&source, target) {
        let _ = std::fs::rename(&old, target);
        return Err(DownloadError::CantInstall(error.to_string()));
    }
    Ok(())
}

/// Windows 下若输入法后台刚收到卸载配置、正在释放 mmap 权重，短暂重试后再改名换出旧目录。
fn rename_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        for attempt in 0..16 {
            match std::fs::rename(from, to) {
                Ok(()) => return Ok(()),
                Err(error)
                    if error.kind() == std::io::ErrorKind::PermissionDenied && attempt < 15 =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                Err(error) => return Err(error),
            }
        }
        std::fs::rename(from, to)
    }
    #[cfg(not(windows))]
    {
        std::fs::rename(from, to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;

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

    #[test]
    fn plain_file_replaces_the_previous_one() {
        let root = std::env::temp_dir().join(format!(
            "qingjian-download-file-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let (downloads, work) = (root.join("downloads"), root.join("work"));
        std::fs::create_dir_all(&work).unwrap();
        let install = Install::File {
            dest: "themes/dawn.qjt".to_owned(),
        };
        for content in [b"first".as_slice(), b"second"] {
            let archive = work.join("archive");
            std::fs::write(&archive, content).unwrap();
            install
                .run(&archive, &work, &downloads, "dawn-v0.1.0")
                .unwrap();
            assert_eq!(
                std::fs::read(downloads.join("themes/dawn.qjt")).unwrap(),
                content
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    fn make_archive(path: &Path, dir: &str, file: &str, content: &[u8]) {
        let out = File::create(path).unwrap();
        let encoder = GzEncoder::new(out, Compression::fast());
        let mut builder = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(content.len() as u64);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(&mut header, format!("{dir}/{file}"), content)
            .unwrap();
        builder.into_inner().unwrap().finish().unwrap();
    }

    #[test]
    fn archive_install_writes_and_updates_release_tag() {
        let root = std::env::temp_dir().join(format!(
            "qingjian-download-install-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let downloads = root.join("downloads");
        let work1 = root.join("work1");
        let work2 = root.join("work2");
        std::fs::create_dir_all(&work1).unwrap();
        std::fs::create_dir_all(&work2).unwrap();

        let archive1 = work1.join("v1.tar.gz");
        make_archive(&archive1, "hanzhang/tongbian", "model.qjm", b"v1-weights");
        let install = Install::Archive {
            archive_dir: "hanzhang/tongbian".to_owned(),
            install_dir: "models/hanzhang-tongbian".to_owned(),
        };
        install
            .run(&archive1, &work1, &downloads, "hanzhang-tongbian-v1.0.0")
            .unwrap();

        let installed = downloads.join("models/hanzhang-tongbian");
        assert_eq!(
            std::fs::read_to_string(installed.join(RELEASE_TAG_FILE)).unwrap(),
            "hanzhang-tongbian-v1.0.0"
        );
        assert_eq!(
            std::fs::read(installed.join("model.qjm")).unwrap(),
            b"v1-weights"
        );

        let archive2 = work2.join("v2.tar.gz");
        make_archive(&archive2, "hanzhang/tongbian", "model.qjm", b"v2-weights");
        install
            .run(
                &archive2,
                &work2,
                &downloads,
                "hanzhang-tongbian-2026-11-20",
            )
            .unwrap();

        assert_eq!(
            std::fs::read_to_string(installed.join(RELEASE_TAG_FILE)).unwrap(),
            "hanzhang-tongbian-2026-11-20"
        );
        assert_eq!(
            std::fs::read(installed.join("model.qjm")).unwrap(),
            b"v2-weights"
        );

        let _ = std::fs::remove_dir_all(&root);
    }
}
