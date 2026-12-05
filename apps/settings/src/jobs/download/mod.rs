//! 后台下载：「实验功能」的模型与「词库」页的词库都走 `qingjian_download`，要下什么由两个仓库的清单定（见 `model_index`、`qingjian_download::dicts`）。
//! 这里是设置程序这一头：装到哪、清单缓存在哪、怎么叫醒窗口、出错时按界面语言怎么说。
//! 关掉设置窗口下载也就停了（排着的也丢掉），下次从头下。

use std::path::PathBuf;
use std::sync::Arc;

use bamboo_slip::Waker;
use qingjian_download::{DownloadError, Notify};

use crate::i18n::{tr, tr_args};

/// 下载的东西装在哪：下面的 `dicts/`、`glossaries/`、`models/` 与输入法读的同一处。
pub fn downloads_dir() -> Option<PathBuf> {
    crate::system::paths::user_dirs().map(|dirs| dirs.downloads())
}

/// 两个仓库的清单缓存在哪。
pub fn cache_dir() -> Option<PathBuf> {
    crate::system::paths::user_dirs().map(|dirs| dirs.cache())
}

/// 下载线程与取清单的线程有变化时叫醒窗口。
pub fn notify(waker: Option<Waker>) -> Option<Notify> {
    waker.map(|waker| Arc::new(move || waker.wake()) as Notify)
}

/// 出错原因，按界面语言写。
pub fn describe(error: &DownloadError) -> String {
    let with = |key, detail: &String| tr_args(key, &[("error", detail)]);
    match error {
        DownloadError::NoDataDir => tr("common.no_data_dir").to_owned(),
        DownloadError::CantStart(detail) => with("download.cant_start", detail),
        DownloadError::NoThread(detail) => with("download.no_thread", detail),
        DownloadError::CantCreateDir(detail) => with("download.cant_create_dir", detail),
        DownloadError::CantWrite(detail) => with("download.cant_write", detail),
        DownloadError::BadChecksum { name } => tr_args("download.bad_checksum", &[("name", name)]),
        DownloadError::BadArchive => tr("download.bad_archive").to_owned(),
        DownloadError::WrongManifest => tr("download.wrong_manifest").to_owned(),
        DownloadError::ManifestSize => tr("download.manifest_size").to_owned(),
        DownloadError::BadManifest(detail) => with("download.bad_manifest", detail),
        DownloadError::Unreachable => tr("download.unreachable").to_owned(),
        DownloadError::ManifestTooLarge => tr("download.manifest_too_large").to_owned(),
        DownloadError::TooLarge => tr("download.too_large").to_owned(),
        DownloadError::Timeout => tr("download.timeout").to_owned(),
        DownloadError::Status(status) => tr_args("download.status", &[("status", status)]),
        DownloadError::Network(detail) => with("download.network", detail),
        DownloadError::CantCreateInstallDir(detail) => {
            with("download.cant_create_model_dir", detail)
        }
        DownloadError::UnpackFailed(detail) => with("download.unpack_failed", detail),
        DownloadError::CantOpen(detail) => with("download.cant_open", detail),
        DownloadError::NoArchiveDir => tr("download.no_model_dir").to_owned(),
        DownloadError::CantMoveOld(detail) => with("download.cant_move_old", detail),
        DownloadError::CantInstall(detail) => with("download.cant_install", detail),
        DownloadError::BadIndex(detail) => with("download.bad_index", detail),
        DownloadError::IndexTooNew => tr("download.index_too_new").to_owned(),
        DownloadError::UnsignedManifest => tr("download.unsigned_manifest").to_owned(),
        DownloadError::UntrustedSignature => tr("download.untrusted_signature").to_owned(),
        DownloadError::MalformedSignature => tr("download.malformed_signature").to_owned(),
        DownloadError::Cancelled => tr("download.cancelled").to_owned(),
    }
}
