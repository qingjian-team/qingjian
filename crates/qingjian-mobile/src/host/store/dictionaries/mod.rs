//! 词库管理：列出、导入与删除自己的词库，参考词库清单。

pub(in crate::host::store) mod entry;
pub(in crate::host::store) mod page;
pub(in crate::host::store) mod request;

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::host::into_c_string;
use crate::host::store::DOMAIN_PREFIX;
use crate::host::store::dictionaries::entry::DictionaryEntry;
use crate::host::store::dictionaries::page::DictionaryPage;
use crate::host::store::dictionaries::request::DictionaryRequest;
use crate::host::store::domains_dir;
use crate::host::store::downloaded_dicts_dir;
use crate::host::store::imported_dir;
use qingjian_dictionary::{Dictionary, DictionaryError, import};
use std::ffi::c_char;
use std::path::{Path, PathBuf};

pub(in crate::host::store) fn qj_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "qj"))
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?.to_owned();
            (!stem.starts_with('.')).then_some((stem, path))
        })
        .collect();
    files.sort();
    files
}

pub(in crate::host::store) fn my_dict_files(user_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut all = qj_files(&imported_dir(user_dir));
    all.extend(qj_files(&downloaded_dicts_dir(user_dir)));
    all
}

pub(in crate::host::store) fn list_dict_entries(
    files: Vec<(String, PathBuf)>,
    downloaded: Option<&Path>,
) -> Vec<DictionaryEntry> {
    files
        .into_iter()
        .filter_map(|(id, path)| match Dictionary::from_path(&path) {
            Ok(dictionary) => {
                let metadata = dictionary.metadata();
                let name = metadata.map_or(id.as_str(), |m| m.name.as_str());
                Some(DictionaryEntry {
                    name: name.strip_prefix(DOMAIN_PREFIX).unwrap_or(name).to_owned(),
                    license: metadata.map(|m| m.license.clone()).unwrap_or_default(),
                    entries: dictionary.len(),
                    downloaded: downloaded.is_some_and(|dir| path.starts_with(dir)),
                    id,
                })
            }
            Err(error) => {
                tracing::warn!(%error, file = %path.display(), "dictionary unreadable, not listed");
                None
            }
        })
        .collect()
}

pub(in crate::host::store) fn reference_dictionaries(data_dir: &Path) -> Vec<Dictionary> {
    let mut references = Vec::new();
    let mut read = |path: &Path| {
        if let Ok(dictionary) = Dictionary::from_path(path) {
            references.push(dictionary);
        }
    };
    let packed = data_dir.join("dict.qj");
    let base = if packed.is_file() {
        packed
    } else {
        data_dir.join("dict.tsv")
    };
    read(&base);
    for (_, path) in qj_files(&domains_dir(data_dir)) {
        read(&path);
    }
    references
}

pub(in crate::host::store) fn import_one_dictionary(
    source: &Path,
    data_dir: &Path,
    user_dir: &Path,
) -> String {
    let references = reference_dictionaries(data_dir);
    let borrowed: Vec<&Dictionary> = references.iter().collect();
    match import::import_dictionary(source, &imported_dir(user_dir), &borrowed) {
        Ok(done) => {
            let imported = &done.imported;
            let mut message = format!("已导入「{}」，共 {} 条", imported.name, imported.entries);
            if let Some(report) = &done.report
                && !report.unknown.is_empty()
            {
                message.push_str(&format!(
                    "；{} 条跳过（字不在随包词库）",
                    report.unknown.len()
                ));
            }
            message
        }
        Err(error) => match error {
            DictionaryError::CodeWords => {
                "导入失败：这是五笔词库（第二列是编码），手机上暂不支持导入五笔词库".to_owned()
            }
            DictionaryError::NoWordEntries => {
                "导入失败：词表里的字都不在随包词库，推不出读音".to_owned()
            }
            DictionaryError::Corrupt(_) | DictionaryError::Line { .. } => {
                "导入失败：没有可用的词条，每行应为「词<Tab>拼音<Tab>词频」或纯词表".to_owned()
            }
            _ => "导入失败：文件不可读或格式不受支持".to_owned(),
        },
    }
}

pub(in crate::host::store) fn remove_one_dictionary(user_dir: &Path, id: &str) -> String {
    let Some((_, path)) = my_dict_files(user_dir)
        .into_iter()
        .find(|(stem, _)| stem == id)
    else {
        return String::new();
    };
    match std::fs::remove_file(&path) {
        Ok(()) => "已删除".to_owned(),
        Err(_) => "删除失败".to_owned(),
    }
}

/// 词库列表 / 导入 / 删除（请求 JSON：`{"import":"/path","remove":"id"}`）。
///
/// # Safety
/// 所有非空指针必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_host_dictionaries_json(
    data_dir: *const c_char,
    user_dir: *const c_char,
    request_json: *const c_char,
) -> *mut c_char {
    ffi_guard("qj_host_dictionaries_json", || {
        let (Some(data_dir), Some(user_dir)) = (
            unsafe { c_str_opt(data_dir) }.map(Path::new),
            unsafe { c_str_opt(user_dir) }.map(Path::new),
        ) else {
            return std::ptr::null_mut();
        };
        let req_str = unsafe { c_str_opt(request_json) }.unwrap_or("{}");
        let request: DictionaryRequest = serde_json::from_str(req_str).unwrap_or_default();
        let mut message = String::new();
        if let Some(source) = &request.import {
            message = import_one_dictionary(Path::new(source), data_dir, user_dir);
        }
        if let Some(id) = &request.remove {
            message = remove_one_dictionary(user_dir, id);
        }
        let page = DictionaryPage {
            domains: list_dict_entries(qj_files(&domains_dir(data_dir)), None),
            imported: list_dict_entries(
                my_dict_files(user_dir),
                Some(&downloaded_dicts_dir(user_dir)),
            ),
            message,
        };
        into_c_string(serde_json::to_string(&page).unwrap_or_default())
    })
}
