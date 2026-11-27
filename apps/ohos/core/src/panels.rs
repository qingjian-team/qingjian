//! 面板与数据的出口：符号 / 表情目录、常用排序、剪贴板历史、常用语、拆词与代码显示。
//! 出口语义对齐安卓 `jni/catalog.rs` 与 `jni/clipboard/mod.rs`：请求是 JSON（`op` 区分），
//! 回的是操作之后的整份列表 JSON；都拦 panic，失败返回 null，壳当作没变。

use std::os::raw::{c_char, c_int};
use std::panic::{self, AssertUnwindSafe};
use std::path::Path;

use serde::Serialize;

use qingjian_shell::{ClipboardRequest, PhraseRequest};

use crate::out::{c_str, catch, handle_of, to_ptr};

/// 面板数据与 store 出口共用的「跑一段可能 panic 的读盘操作」；炸了返回 null。
fn read_ptr<T: Serialize>(what: &str, read: impl FnOnce() -> T) -> *mut c_char {
    match panic::catch_unwind(AssertUnwindSafe(read)) {
        Ok(value) => match serde_json::to_string(&value) {
            Ok(json) => to_ptr(json),
            Err(_) => std::ptr::null_mut(),
        },
        Err(_) => {
            tracing::error!("{what}时 panic");
            std::ptr::null_mut()
        }
    }
}

/// 解请求 JSON；解不开记日志并返回 `None`。
fn request_of<T>(what: &str, json: Option<String>) -> Option<T>
where
    T: serde::de::DeserializeOwned,
{
    let json = json?;
    match serde_json::from_str(&json) {
        Ok(request) => Some(request),
        Err(error) => {
            tracing::warn!(%error, what, "请求解不开");
            None
        }
    }
}

/// `limit` 是设置里的最大条数；负数按缺省。
fn limit(value: c_int) -> usize {
    usize::try_from(value).unwrap_or(qingjian_learning::DEFAULT_CLIPBOARD_LIMIT)
}

/// 两个字符串参数一起取；任一为 null 或 panic 返回 `None`。
fn strings2(a: *const c_char, b: *const c_char) -> Option<(String, String)> {
    catch(|| Some((c_str(a)?, c_str(b)?))).flatten()
}

/// [`qingjian_shell::store::catalog::catalog_json`]：符号与表情目录；出错返回 null，壳把面板留空。
#[unsafe(no_mangle)]
pub extern "C" fn qj_panel_catalog() -> *mut c_char {
    match panic::catch_unwind(qingjian_shell::store::catalog::catalog_json) {
        Ok(json) => to_ptr(json),
        Err(_) => {
            tracing::error!("取面板目录时 panic");
            std::ptr::null_mut()
        }
    }
}

/// 一个 emoji 的五档肤色（JSON 数组，浅到深）；不能接肤色的是空数组。
#[unsafe(no_mangle)]
pub extern "C" fn qj_skin_tones(text: *const c_char) -> *mut c_char {
    let text = catch(|| c_str(text)).flatten();
    match text {
        Some(text) => catch(|| {
            let tones = qingjian_core::skin_tone_variants(&text);
            serde_json::to_string(&tones).ok()
        })
        .flatten()
        .map(to_ptr)
        .unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

/// 「常用」该显示的条目（JSON 数组），用过的在前；`group` 是「符号」或「表情」。
#[unsafe(no_mangle)]
pub extern "C" fn qj_panel_common(user_dir: *const c_char, group: *const c_char) -> *mut c_char {
    let Some((user_dir, group)) = strings2(user_dir, group) else {
        return std::ptr::null_mut();
    };
    catch(|| {
        let items = qingjian_shell::store::catalog::common(Path::new(&user_dir), &group);
        serde_json::to_string(&items).ok()
    })
    .flatten()
    .map(to_ptr)
    .unwrap_or(std::ptr::null_mut())
}

/// 面板里点了一格，记一次使用。
#[unsafe(no_mangle)]
pub extern "C" fn qj_record_panel_use(user_dir: *const c_char, item: *const c_char) {
    let Some((user_dir, item)) = strings2(user_dir, item) else {
        return;
    };
    let _ = panic::catch_unwind(AssertUnwindSafe(|| {
        qingjian_shell::store::catalog::record_use(Path::new(&user_dir), &item);
    }));
}

/// 剪贴板历史：`request` 是 [`ClipboardRequest`] 的 JSON（list / add / remove / edit / clear），
/// 回操作之后的整份列表；出错返回 null，壳当作没变。
#[unsafe(no_mangle)]
pub extern "C" fn qj_clipboard(
    user_dir: *const c_char,
    request: *const c_char,
    max: c_int,
) -> *mut c_char {
    let Some((user_dir, request)) = strings2(user_dir, request) else {
        return std::ptr::null_mut();
    };
    let Some(request) = request_of::<ClipboardRequest>("剪贴板请求", Some(request)) else {
        return std::ptr::null_mut();
    };
    read_ptr("剪贴板操作", || {
        qingjian_shell::clipboard(Path::new(&user_dir), request, limit(max))
    })
}

/// 常用语：`request` 是 [`PhraseRequest`] 的 JSON（list / add / update / remove / top）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_phrases(user_dir: *const c_char, request: *const c_char) -> *mut c_char {
    let Some((user_dir, request)) = strings2(user_dir, request) else {
        return std::ptr::null_mut();
    };
    let Some(request) = request_of::<PhraseRequest>("常用语请求", Some(request)) else {
        return std::ptr::null_mut();
    };
    read_ptr("常用语操作", || {
        qingjian_shell::phrases(Path::new(&user_dir), request)
    })
}

/// 常用语编辑框的缺省分组与输入码长度（[`PhraseRules`] 的 JSON）。
#[unsafe(no_mangle)]
pub extern "C" fn qj_phrase_rules() -> *mut c_char {
    read_ptr("取常用语规则", qingjian_shell::phrase_rules)
}

/// 拆词：一段文字切成可点选的小块（JSON 字符串数组）；句柄无效回 null。
#[unsafe(no_mangle)]
pub extern "C" fn qj_text_pieces(handle: i64, text: *const c_char) -> *mut c_char {
    let text = catch(|| c_str(text)).flatten();
    match text {
        Some(text) => catch(|| handle_of(handle).map(|h| h.session.pieces(&text)))
            .flatten()
            .map(|pieces| read_ptr("拆词", || pieces))
            .unwrap_or(std::ptr::null_mut()),
        None => std::ptr::null_mut(),
    }
}

/// 常用语改过之后重挂带输入码的那些。
#[unsafe(no_mangle)]
pub extern "C" fn qj_reload_phrases(handle: i64, user_dir: *const c_char) {
    let user_dir = catch(|| c_str(user_dir)).flatten();
    if let Some(user_dir) = user_dir {
        let _ = panic::catch_unwind(AssertUnwindSafe(|| {
            if let Some(h) = handle_of(handle) {
                h.session.reload_phrases(Path::new(&user_dir));
            }
        }));
    }
}

/// 剪贴板卡片的代码显示（[`CodeView`] 的 JSON）：像不像代码、高亮片段。
#[unsafe(no_mangle)]
pub extern "C" fn qj_code_view(text: *const c_char) -> *mut c_char {
    let text = catch(|| c_str(text)).flatten();
    match text {
        Some(text) => read_ptr("认代码", || qingjian_shell::code_view(&text)),
        None => std::ptr::null_mut(),
    }
}
