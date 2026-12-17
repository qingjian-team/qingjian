//! 在线词库与释义表的下载：列表、开始、取消与状态。

pub(in crate::host::store) mod center;
pub(in crate::host::store) mod item;
pub(in crate::host::store) mod page;
pub(in crate::host::store) mod request;
pub(in crate::host::store) mod state;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::host::into_c_string;
use crate::host::store::downloads::center::DownloadCenter;
use crate::host::store::downloads::request::DownloadRequest;
use crate::host::store::downloads_dir;
use qingjian_download::DownloadError;
use std::ffi::c_char;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

pub(in crate::host::store) static DOWNLOAD_CENTER: Mutex<Option<DownloadCenter>> = Mutex::new(None);

pub(in crate::host::store) fn download_error_code(error: &DownloadError) -> &'static str {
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

/// 在线词库与释义表下载中心（请求 JSON：`{"fetch":true,"download":"id","cancel":"id","remove":"id"}`）。
///
/// # Safety
/// 所有非空指针必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_downloads_json(
    user_dir: *const c_char,
    request_json: *const c_char,
) -> *mut c_char {
    ffi_guard("qj_host_downloads_json", || {
        let Some(user_dir) = (unsafe { c_str_opt(user_dir) }).map(Path::new) else {
            return std::ptr::null_mut();
        };
        let req_str = unsafe { c_str_opt(request_json) }.unwrap_or("{}");
        let request: DownloadRequest = serde_json::from_str(req_str).unwrap_or_default();
        let dir = downloads_dir(user_dir);
        let mut slot = DOWNLOAD_CENTER
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if slot.as_ref().is_none_or(|center| center.dir != dir) {
            *slot = Some(DownloadCenter::new(dir));
        }
        let page = slot.as_mut().expect("download center").handle(&request);
        into_c_string(serde_json::to_string(&page).unwrap_or_default())
    })
}
