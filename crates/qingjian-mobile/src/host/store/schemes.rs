//! 方案管理的 C ABI，逻辑在 [`crate::schemes`]。

use std::ffi::c_char;
use std::path::Path;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::host::into_c_string;
use crate::schemes::SchemeRequest;

/// 方案列表 / 导入 / 移除（请求 JSON：`{"import":"/path","id_hint":"...","remove":"id"}`）。
///
/// # Safety
/// 所有非空指针必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_schemes_json(
    data_dir: *const c_char,
    user_dir: *const c_char,
    request_json: *const c_char,
) -> *mut c_char {
    ffi_guard("qj_host_schemes_json", || {
        let (Some(data_dir), Some(user_dir)) = (
            unsafe { c_str_opt(data_dir) }.map(Path::new),
            unsafe { c_str_opt(user_dir) }.map(Path::new),
        ) else {
            return std::ptr::null_mut();
        };
        let req_str = unsafe { c_str_opt(request_json) }.unwrap_or("{}");
        let request: SchemeRequest = serde_json::from_str(req_str).unwrap_or_default();
        let page = crate::schemes::manage(data_dir, user_dir, request);
        into_c_string(serde_json::to_string(&page).unwrap_or_default())
    })
}
