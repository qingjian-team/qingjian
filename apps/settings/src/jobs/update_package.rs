//! 「关于」页下载与安装新版本：包下到缓存目录的 `updates/`，用户点「安装」才核对并交给系统安装程序。
//! 装完由安装程序重新打开设置，这时缓存里留着的版本号等于自己的版本，就说一句「已更新到」。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use bamboo_slip::Waker;
use qingjian_download::{DownloadError, Package, PackageDownload, Stage};
use qingjian_update::{Available, Checker, Version};

use super::download::{describe, notify};
use crate::i18n::tr_args;
use crate::system::installer::{self, Outcome};

/// 点「安装」时写下目标版本号的文件，与安装包放在一起。
const TARGET_FILE: &str = "installing-version";

/// 新版本那一行走到哪了。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Available,
    Connecting,
    Downloading {
        done: u64,
        total: u64,
    },
    Ready,

    /// 系统安装程序已经打开，由用户在那边走完（macOS）。
    Opened,

    Installing,
    /// 下载或安装没成，带给用户看的整句话。
    Failed(String),
}

type Launched = Arc<Mutex<Option<Result<Outcome, String>>>>;

#[derive(Default)]
pub struct UpdatePackage {
    /// 没有缓存目录时为 `None`，开始下就报错。
    dir: Option<PathBuf>,

    /// 正在下的和它的文件名。
    download: Option<(String, PackageDownload)>,

    /// 正在交给系统安装程序，结果写在这里。
    launching: Option<Launched>,

    opened: bool,

    error: Option<String>,

    /// 刚更新到的版本。
    pub updated: Option<String>,
}

impl UpdatePackage {
    /// 读上次留下的：刚装完就记下版本并清掉安装包；没装的包仍是 `available` 要的那个才留着。
    pub fn load(current: &str, available: Option<&Available>) -> Self {
        // 测试不碰本机真的缓存
        let dir = crate::system::paths::user_dirs()
            .filter(|_| !cfg!(test))
            .map(|dirs| dirs.cache().join("updates"));
        Self::load_from(dir, current, available)
    }

    /// 测试用：指定安装包放在哪。
    #[cfg(test)]
    pub fn in_dir(dir: PathBuf) -> Self {
        Self {
            dir: Some(dir),
            ..Self::default()
        }
    }

    fn load_from(dir: Option<PathBuf>, current: &str, available: Option<&Available>) -> Self {
        let mut updated = None;
        if let Some(dir) = dir.as_deref().filter(|dir| dir.is_dir()) {
            let target = std::fs::read_to_string(dir.join(TARGET_FILE)).unwrap_or_default();
            if Version::parse(&target).is_some_and(|target| Version::parse(current) == Some(target))
            {
                updated = Some(target);
            }
            let wanted = available
                .and_then(|found| found.package.as_ref())
                .is_some_and(|package| package.downloaded(dir).is_some());
            if !wanted && let Err(error) = std::fs::remove_dir_all(dir) {
                tracing::warn!(%error, "old update packages not removed");
            }
        }
        Self {
            dir,
            updated,
            ..Self::default()
        }
    }

    pub fn step(&self, package: &Package) -> Step {
        if self.launching.is_some() {
            return Step::Installing;
        }
        if let Some((file, download)) = &self.download
            && *file == package.file
        {
            match download.stage() {
                Stage::Downloading { total: 0, .. } => return Step::Connecting,
                Stage::Downloading { done, total } => return Step::Downloading { done, total },
                _ => {}
            }
        }
        if let Some(error) = &self.error {
            return Step::Failed(error.clone());
        }
        match (self.has(package), self.opened) {
            (true, true) => Step::Opened,
            (true, false) => Step::Ready,
            (false, _) => Step::Available,
        }
    }

    /// 包已经下好：安装没成时「重试」不用重下。
    pub fn has(&self, package: &Package) -> bool {
        self.dir
            .as_deref()
            .is_some_and(|dir| package.downloaded(dir).is_some())
    }

    pub fn start(&mut self, package: Package, waker: Option<Waker>) {
        self.error = None;
        self.opened = false;
        self.download = None;
        let file = package.file.clone();
        let started = self
            .dir
            .clone()
            .ok_or(DownloadError::NoDataDir)
            .and_then(|dir| PackageDownload::start(package, dir, notify(waker)));
        match started {
            Ok(download) => self.download = Some((file, download)),
            Err(error) => self.error = Some(download_failed(&error)),
        }
    }

    pub fn cancel(&mut self) {
        self.download = None;
    }

    /// 核对安装包并交给系统安装程序；两步都要等，放在自己的线程里。
    pub fn install(&mut self, version: &str, package: Package, waker: Option<Waker>) {
        let Some(dir) = self.dir.clone().filter(|_| self.launching.is_none()) else {
            return;
        };
        self.error = None;
        let slot = Launched::default();
        self.launching = Some(Arc::clone(&slot));
        let version = version.to_owned();
        std::thread::spawn(move || {
            let result = launch(&package, &dir, &version);
            tracing::info!(version, ?result, "update installer");
            *slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(result);
            if let Some(waker) = waker {
                waker.wake();
            }
        });
    }

    /// 收下后台的进展；有变化返回 `true`。
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some((_, download)) = &self.download {
            changed = true;
            match download.stage() {
                Stage::Downloading { .. } => {}
                Stage::Failed(error) => {
                    self.error = Some(download_failed(&error));
                    self.download = None;
                }
                _ => self.download = None,
            }
        }
        let launched = self.launching.as_ref().and_then(|slot| {
            slot.lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
        });
        if let Some(result) = launched {
            changed = true;
            self.launching = None;
            match result {
                Ok(Outcome::Opened) => self.opened = true,
                Ok(Outcome::Declined) => {}
                Err(error) => self.error = Some(error),
            }
        }
        changed
    }
}

fn launch(package: &Package, dir: &Path, version: &str) -> Result<Outcome, String> {
    let path = package
        .verify(dir)
        .map_err(|error| download_failed(&error))?;
    if let Err(error) = std::fs::write(dir.join(TARGET_FILE), version) {
        tracing::warn!(%error, "update target not recorded");
    }
    installer::launch(&path)
}

/// 本程序的版本号，与检查更新用的同一个（测试时可被环境变量顶替）。
pub fn current_version() -> String {
    Checker::effective_version(super::update_check::VERSION)
}

fn download_failed(error: &DownloadError) -> String {
    tr_args(
        "experimental.download_failed",
        &[("error", &describe(error))],
    )
}

/// 刚更新完的那句话。
pub fn updated_text(version: &str) -> String {
    let key = if cfg!(windows) {
        "about.updated_windows"
    } else {
        "about.updated"
    };
    tr_args(key, &[("version", &version)])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn available(package: Package) -> Available {
        Available {
            version: "0.4.3".to_owned(),
            channel: "stable".to_owned(),
            date: String::new(),
            notes: Vec::new(),
            url: String::new(),
            package: Some(package),
            mirrors: Vec::new(),
        }
    }

    fn package() -> Package {
        Package {
            file: "qingjian-0.4.3-macos-arm64.pkg".to_owned(),
            size: 3,
            sha256: "a".repeat(64),
            urls: vec!["https://example.com/a.pkg".to_owned()],
        }
    }

    fn dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("qingjian-updates-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(package().file), "abc").unwrap();
        dir
    }

    #[test]
    fn a_downloaded_package_is_still_ready_after_reopening_settings() {
        let dir = dir("ready");
        let found = available(package());
        let update = UpdatePackage::load_from(Some(dir.clone()), "0.4.2", Some(&found));
        assert_eq!(update.step(&package()), Step::Ready);
        assert_eq!(update.updated, None);
        // 又出了更新的版本：旧包不算
        let newer = Package {
            file: "qingjian-0.4.4-macos-arm64.pkg".to_owned(),
            ..package()
        };
        assert_eq!(update.step(&newer), Step::Available);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn opening_the_new_version_reports_it_once_and_clears_the_package() {
        let dir = dir("updated");
        std::fs::write(dir.join(TARGET_FILE), "0.4.3").unwrap();
        let update = UpdatePackage::load_from(Some(dir.clone()), "0.4.3", None);
        assert_eq!(update.updated.as_deref(), Some("0.4.3"));
        assert!(!dir.exists());
        let update = UpdatePackage::load_from(Some(dir), "0.4.3", None);
        assert_eq!(update.updated, None);
    }

    #[test]
    fn a_damaged_package_is_not_handed_to_the_installer() {
        let dir = dir("damaged");
        assert!(launch(&package(), &dir, "0.4.3").is_err());
        assert!(package().downloaded(&dir).is_none());
        assert!(!dir.join(TARGET_FILE).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
