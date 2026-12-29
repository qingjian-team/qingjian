//! 宿主 App 数据管理 C FFI：词库导入/删除、在线词库/释义下载、生词本、使用统计、学习数据导出与清理。

pub(super) mod dictionaries;
pub(super) mod downloads;
pub(super) mod schemes;
pub(super) mod stats;
pub(super) mod vocabulary;

use super::into_c_string;
use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use qingjian_core::Language;
use qingjian_learning::{ENCOUNTER_LOG_FILE, FrequencyLearner};
use serde_json::json;
use std::ffi::c_char;
use std::path::{Path, PathBuf};
use std::str::FromStr;

pub(in crate::host::store) const DOMAIN_PREFIX: &str = "青简领域词库：";

pub(in crate::host::store) const FREQUENCY_FILE: &str = "user.tsv";

pub(in crate::host::store) const VOCABULARY_FILE: &str = "user-vocab.tsv";

pub(in crate::host::store) const VOCAB_PAGE_LIMIT: usize = 500;

pub(in crate::host::store) fn parse_learning_language(code: &str) -> Option<Language> {
    let trimmed = code.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("off") {
        return None;
    }
    Language::from_str(trimmed)
        .ok()
        .filter(|lang| *lang != Language::Chinese)
}

pub(in crate::host::store) fn domains_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("dicts")
}

pub(in crate::host::store) fn imported_dir(user_dir: &Path) -> PathBuf {
    user_dir.join("dicts")
}

pub(in crate::host::store) fn downloads_dir(user_dir: &Path) -> PathBuf {
    user_dir.join("downloads")
}

pub(in crate::host::store) fn downloaded_dicts_dir(user_dir: &Path) -> PathBuf {
    downloads_dir(user_dir).join("dicts")
}

/// 列出可导出的学习数据文件 JSON 数组 `[{"name":"...","path":"..."}]`（排除剪贴板与密钥）。
///
/// # Safety
/// `user_dir` 必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_learning_export_files_json(
    user_dir: *const c_char,
) -> *mut c_char {
    ffi_guard("qj_host_learning_export_files_json", || {
        let Some(user_dir) = (unsafe { c_str_opt(user_dir) }).map(Path::new) else {
            return std::ptr::null_mut();
        };
        let mut files: Vec<(String, PathBuf)> = std::fs::read_dir(user_dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .filter(|path| path.extension().is_some_and(|e| e == "tsv" || e == "json"))
            .filter(|path| {
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                name != "clipboard-sync-state.json"
            })
            .filter_map(|path| Some((path.file_name()?.to_str()?.to_owned(), path)))
            .collect();
        files.sort();
        let arr: Vec<_> = files
            .into_iter()
            .map(|(name, path)| json!({ "name": name, "path": path.to_string_lossy() }))
            .collect();
        into_c_string(serde_json::Value::Array(arr).to_string())
    })
}

/// 清空学习数据（`habits` 为输入习惯，`vocabulary` 为生词本与时间线）；返回删除的文件数。
///
/// # Safety
/// `user_dir` 必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_clear_learning(
    user_dir: *const c_char,
    habits: u8,
    vocabulary: u8,
) -> u32 {
    ffi_guard("qj_host_clear_learning", || {
        let Some(user_dir) = (unsafe { c_str_opt(user_dir) }).map(Path::new) else {
            return 0;
        };
        let mut targets = Vec::new();
        if habits != 0 {
            targets.extend(FrequencyLearner::files(&user_dir.join(FREQUENCY_FILE)));
        }
        if vocabulary != 0 {
            targets.push(user_dir.join(VOCABULARY_FILE));
            targets.push(user_dir.join(ENCOUNTER_LOG_FILE));
        }
        let mut removed = 0u32;
        for path in targets {
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
        removed
    })
}

pub(in crate::host::store) fn color_hex(c: bamboo_slip::Color) -> u32 {
    (u32::from(c.a) << 24) | (u32::from(c.r) << 16) | (u32::from(c.g) << 8) | u32::from(c.b)
}

/// 导出全部内置主题在指定深浅模式下的真实键盘配色预览 JSON 数组。
#[unsafe(no_mangle)]
pub extern "C" fn qj_host_themes_json(dark: u8) -> *mut c_char {
    ffi_guard("qj_host_themes_json", || {
        use crate::theme::MobilePalette;
        use qingjian_render::Theme;

        let is_dark = dark != 0;
        let list: Vec<_> = Theme::builtins()
            .iter()
            .map(|theme| {
                let p = MobilePalette::from_theme_id(theme.id(), is_dark);
                json!({
                    "id": theme.id(),
                    "name": theme.name(),
                    "dark": p.dark,
                    "board": color_hex(p.board),
                    "strip_bg": color_hex(p.strip_bg),
                    "key": color_hex(p.key),
                    "function_key": color_hex(p.function_key),
                    "brand": color_hex(p.brand),
                    "on_brand": color_hex(p.on_brand),
                    "text": color_hex(p.text),
                    "gloss": color_hex(p.gloss),
                })
            })
            .collect();
        into_c_string(serde_json::Value::Array(list).to_string())
    })
}

/// 检查指定学习语言是否已有本地释义表（下载目录、用户目录或随包目录）；存在返回 1，否则 0。
///
/// # Safety
/// 所有非空指针必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_has_glossary(
    data_dir: *const c_char,
    user_dir: *const c_char,
    language: *const c_char,
) -> u8 {
    ffi_guard("qj_host_has_glossary", || {
        let (Some(data_dir), Some(user_dir), Some(lang_str)) = (
            unsafe { c_str_opt(data_dir) }.map(Path::new),
            unsafe { c_str_opt(user_dir) }.map(Path::new),
            unsafe { c_str_opt(language) },
        ) else {
            return 0;
        };
        let Some(lang) = parse_learning_language(lang_str) else {
            return 1;
        };
        let code = lang.code();
        let filename = format!("glossary-{code}.qj");
        let candidates = [
            downloads_dir(user_dir).join("glossaries").join(&filename),
            user_dir.join("glossaries").join(&filename),
            data_dir.join(&filename),
            data_dir.join("glossaries").join(&filename),
        ];
        u8::from(candidates.iter().any(|p| p.is_file()))
    })
}
