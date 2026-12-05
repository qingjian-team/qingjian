//! 词库页「可下载的词库」「可下载的释义表」：清单、下载、核对、解压都走 `qingjian_download`（与桌面设置程序同一套），
//! 这里只管装到哪和给壳报进度。装进学习数据目录的 `downloads/`：释义表在 `glossaries/`（输入法先找这里再找随包的），附加词库在 `dicts/`。
//! 壳在词库页开着时隔一会儿来问一次（[`downloads`]），有装好的就提示并通知输入法重挂。

mod center;
mod item;
mod page;
mod request;
mod state;

pub use item::DownloadItem;
pub use page::DownloadPage;
pub use request::DownloadRequest;
pub use state::DownloadState;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use qingjian_download::DownloadError;

use center::DownloadCenter;

static CENTER: Mutex<Option<DownloadCenter>> = Mutex::new(None);

/// 下载的东西装在哪。
pub(crate) fn downloads_dir(user_dir: &Path) -> PathBuf {
    user_dir.join("downloads")
}

pub fn downloads(user_dir: &Path, request: &DownloadRequest) -> DownloadPage {
    let dir = downloads_dir(user_dir);
    let mut slot = CENTER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.as_ref().is_none_or(|center| center.dir() != dir) {
        *slot = Some(DownloadCenter::new(dir));
    }
    slot.as_mut().expect("just filled").handle(request)
}

pub fn downloads_json(user_dir: &Path, request: &str) -> String {
    let request: DownloadRequest = serde_json::from_str(request).unwrap_or_else(|error| {
        tracing::warn!(%error, "download request unreadable, only reporting");
        DownloadRequest::default()
    });
    serde_json::to_string(&downloads(user_dir, &request)).unwrap_or_default()
}

/// 失败原因分成壳上说得清的几类：`network` 网络不通、`corrupt` 下到的文件不对、`storage` 存不下或解不开、`newer` 要先更新输入法。
fn error_code(error: &DownloadError) -> &'static str {
    match error {
        DownloadError::Unreachable
        | DownloadError::Timeout
        | DownloadError::Status(_)
        | DownloadError::Network(_)
        | DownloadError::CantStart(_)
        | DownloadError::Cancelled => "network",
        DownloadError::BadChecksum { .. }
        | DownloadError::BadArchive
        | DownloadError::WrongManifest
        | DownloadError::ManifestSize
        | DownloadError::BadManifest(_)
        | DownloadError::ManifestTooLarge
        | DownloadError::TooLarge
        | DownloadError::UnsignedManifest
        | DownloadError::UntrustedSignature
        | DownloadError::MalformedSignature
        | DownloadError::BadIndex(_) => "corrupt",
        DownloadError::IndexTooNew => "newer",
        DownloadError::NoDataDir
        | DownloadError::NoThread(_)
        | DownloadError::CantCreateDir(_)
        | DownloadError::CantWrite(_)
        | DownloadError::CantCreateInstallDir(_)
        | DownloadError::UnpackFailed(_)
        | DownloadError::CantOpen(_)
        | DownloadError::NoArchiveDir
        | DownloadError::CantMoveOld(_)
        | DownloadError::CantInstall(_) => "storage",
    }
}
