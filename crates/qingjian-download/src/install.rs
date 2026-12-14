//! 下完、核对过之后怎么装：模型是 tar.gz 里的一个目录，词库是一个 `.qjz`。中途失败都不动原来装着的。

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
        }
    }
}

/// 解压出来的 tar 最多这么大，口径与 `.qjz` 那边一致（见 `qingjian_format::qjz`）：
/// 按压缩后的体积算，夹在 64 MiB 与 1 GiB 之间。模型权重几乎压不动，解开后只比压缩包略大
/// （最大的知意高精压缩后约 200 MB、解开约 240 MB），正常包离上限很远；几 MB 的包则撑不出几十 GB 把盘写满。
const MIN_UNPACKED: u64 = 64 << 20;

const MAX_UNPACKED: u64 = 1 << 30;

const MAX_RATIO: u64 = 64;

fn unpack_limit(compressed: u64) -> u64 {
    compressed
        .saturating_mul(MAX_RATIO)
        .clamp(MIN_UNPACKED, MAX_UNPACKED)
}

/// 解压出来的字节数到上限就报错：`tar` 会把这个错误原样传出来，整个安装按失败处理。
struct Capped<R> {
    inner: R,

    /// 还能解出多少字节。
    left: u64,
}

impl<R: std::io::Read> std::io::Read for Capped<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.left == 0 {
            // 正好用完不算超：探一个字节看还有没有内容
            let mut probe = [0u8; 1];
            return match self.inner.read(&mut probe)? {
                0 => Ok(0),
                _ => Err(std::io::Error::other(
                    "model archive unpacks to more than the limit",
                )),
            };
        }
        let want = buf.len().min(self.left as usize);
        let read = self.inner.read(&mut buf[..want])?;
        self.left -= read as u64;
        Ok(read)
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
    let compressed = file
        .metadata()
        .map_err(|error| DownloadError::CantOpen(error.to_string()))?
        .len();
    let decoder = flate2::read::GzDecoder::new(BufReader::new(file));
    let mut tar = tar::Archive::new(Capped {
        inner: decoder,
        left: unpack_limit(compressed),
    });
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
    use std::io::Read;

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

    /// 造一个 `.tar.gz`：里面只有 `archive_dir/zeros.bin`，内容是 `zeros` 个零字节。
    fn gzip_of_zeros(dir: &Path, archive_dir: &str, zeros: u64) -> PathBuf {
        let path = dir.join("model.tar.gz");
        let encoder = flate2::write::GzEncoder::new(
            File::create(&path).unwrap(),
            flate2::Compression::fast(),
        );
        let mut builder = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_size(zeros);
        header.set_mode(0o644);
        header.set_cksum();
        builder
            .append_data(
                &mut header,
                format!("{archive_dir}/zeros.bin"),
                std::io::repeat(0).take(zeros),
            )
            .unwrap();
        let encoder = builder.into_inner().unwrap();
        encoder.finish().unwrap();
        path
    }

    #[test]
    fn a_model_archive_that_unpacks_too_much_is_refused() {
        let dir = std::env::temp_dir().join(format!("qingjian-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let archive = gzip_of_zeros(&dir, "hanzhang/tongbian", 65 << 20);
        assert!(std::fs::metadata(&archive).unwrap().len() < MIN_UNPACKED / 2);

        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let install = Install::Archive {
            archive_dir: "hanzhang/tongbian".to_owned(),
            install_dir: "models/hanzhang-tongbian".to_owned(),
        };
        let error = install.run(&archive, &work, &dir, "test-tag").unwrap_err();
        assert!(matches!(error, DownloadError::UnpackFailed(_)), "{error:?}");
        assert!(!dir.join("models/hanzhang-tongbian").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_normal_model_archive_is_installed() {
        let dir = std::env::temp_dir().join(format!("qingjian-install-ok-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let archive = gzip_of_zeros(&dir, "hanzhang/tongbian", 4096);
        let work = dir.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let install = Install::Archive {
            archive_dir: "hanzhang/tongbian".to_owned(),
            install_dir: "models/hanzhang-tongbian".to_owned(),
        };
        install.run(&archive, &work, &dir, "test-tag").unwrap();
        assert!(dir.join("models/hanzhang-tongbian/zeros.bin").is_file());
        std::fs::remove_dir_all(&dir).unwrap();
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
