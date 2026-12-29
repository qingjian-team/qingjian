//! 自定义双拼与形码方案的管理：列出内置与用户方案、导入与移除，Android 与 iOS 的设置页共用。

mod entry;
mod page;
mod request;

use std::path::Path;

use qingjian_core::ShuangpinScheme;
use qingjian_schemes::import::{SchemeImportError, SchemeKind, import_scheme, remove_scheme};

pub use entry::SchemeItem;
pub use page::SchemePage;
pub use request::SchemeRequest;

/// 先执行可选的导入或删除，再返回最新双拼与形码方案列表。
pub fn manage(data_dir: &Path, user_dir: &Path, request: SchemeRequest) -> SchemePage {
    let mut message = String::new();
    let mut imported_id = None;
    let mut imported_kind = None;
    if let Some(source) = &request.import {
        match import_scheme(user_dir, Path::new(source), request.id_hint.as_deref()) {
            Ok(done) => {
                message = match done.kind {
                    SchemeKind::Shuangpin => format!("已导入双拼方案「{}」", done.label),
                    SchemeKind::Code => {
                        format!(
                            "已导入形码方案「{}」，共 {} 条编码",
                            done.label, done.entries
                        )
                    }
                };
                imported_id = Some(done.id);
                imported_kind = Some(done.kind.key().to_owned());
            }
            Err(error) => {
                message = format_import_error(&error);
            }
        }
    }
    if let Some(id) = &request.remove {
        message = match remove_scheme(user_dir, id) {
            Ok(()) => "已删除".to_owned(),
            Err(_) => "删除失败".to_owned(),
        };
    }
    SchemePage {
        shuangpin: list_shuangpin(data_dir, user_dir),
        code: list_code(data_dir, user_dir),
        message,
        imported_id,
        imported_kind,
    }
}

fn list_shuangpin(data_dir: &Path, user_dir: &Path) -> Vec<SchemeItem> {
    let mut items: Vec<SchemeItem> = ShuangpinScheme::ALL
        .iter()
        .map(|scheme| SchemeItem {
            id: scheme.key().to_owned(),
            label: scheme.label().to_owned(),
            author: String::new(),
            version: String::new(),
            description: String::new(),
            license: String::new(),
            builtin: true,
            removable: false,
        })
        .collect();
    let bundled = data_dir.join(qingjian_schemes::DIR);
    for entry in qingjian_schemes::shuangpin::list(Some(user_dir), Some(&bundled)) {
        items.push(SchemeItem {
            id: entry.id,
            label: entry.label,
            author: entry.meta.author,
            version: entry.meta.version,
            description: entry.meta.description,
            license: entry.meta.license,
            builtin: false,
            removable: true,
        });
    }
    items
}

fn list_code(data_dir: &Path, user_dir: &Path) -> Vec<SchemeItem> {
    let bundled = data_dir.join(qingjian_schemes::DIR);
    let mut items: Vec<SchemeItem> = qingjian_schemes::code::list(Some(user_dir), Some(&bundled))
        .into_iter()
        .map(|entry| SchemeItem {
            id: entry.id,
            label: entry.label,
            author: entry.meta.author,
            version: entry.meta.version,
            description: entry.meta.description,
            license: entry.meta.license,
            builtin: entry.bundled,
            removable: !entry.bundled,
        })
        .collect();
    if !items.iter().any(|item| item.id == qingjian_schemes::WUBI86) {
        items.insert(
            0,
            SchemeItem {
                id: qingjian_schemes::WUBI86.to_owned(),
                label: "五笔（86）".to_owned(),
                author: String::new(),
                version: String::new(),
                description: String::new(),
                license: String::new(),
                builtin: true,
                removable: false,
            },
        );
    }
    items
}

fn format_import_error(error: &SchemeImportError) -> String {
    match error {
        SchemeImportError::MissingDescriptor => {
            "导入失败：找不到 scheme.toml 方案描述文件".to_owned()
        }
        SchemeImportError::InvalidDescriptor(_) => {
            "导入失败：scheme.toml 格式有误，请检查语法与字段".to_owned()
        }
        SchemeImportError::UnsupportedKind(kind) if kind == qingjian_schemes::AUX_KIND => {
            "导入失败：移动端暂不支持自定义辅码方案".to_owned()
        }
        SchemeImportError::UnsupportedKind(kind) => {
            format!("导入失败：不支持的方案类型「{kind}」")
        }
        SchemeImportError::InvalidShuangpin(detail) => {
            format!("导入失败：双拼键位配置有误（{detail}）")
        }
        SchemeImportError::MissingTable => {
            "导入失败：形码方案缺少码表文件，请导入包含 scheme.toml 和码表的目录或压缩包".to_owned()
        }
        SchemeImportError::InvalidTablePath(_) => {
            "导入失败：scheme.toml 中的码表路径不合法".to_owned()
        }
        SchemeImportError::InvalidTable(_) | SchemeImportError::EmptyTable => {
            "导入失败：码表内容为空或格式不对（每行应为「词<Tab>编码<Tab>词频」）".to_owned()
        }
        SchemeImportError::InvalidId(_) => "导入失败：方案 ID 不合法".to_owned(),
        SchemeImportError::NotFound(_) | SchemeImportError::Io(_) => {
            "导入失败：文件不可读或写入失败".to_owned()
        }
    }
}
