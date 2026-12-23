//! 附加词库：随包的领域词库（`Resources/dicts/`，按 `[dictionaries] domains` 挑）与用户目录里导入的、下载的 `.qj`（或 TSV）
//! 文件（`custom/dicts/` 与 `downloads/dicts/`，按 `[dictionaries] disabled` 过滤），经 [`select_extra_dictionaries`]
//! 统一去重择新后一起接到 Engine 上。
//! 通用大词库（`general`）无论来自随包、下载还是 `custom/` 都标成补充词库（排序低主词库一档，见 `Dictionary::set_secondary`）且不双挂；随包的那本缺省打开、列进 `disabled` 才关。

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::DictionariesConfig;
use qingjian_dictionary::{Dictionary, select_extra_dictionaries};

/// 目录里能加载的扩展名，靠前的优先：同名的 `.qj` 与 `.tsv` 只取 `.qj`（开发目录里两者并存）。
const EXTENSIONS: [&str; 2] = ["qj", "tsv"];

/// 可加载文件的快照：用于发现新增、移除与同名更新，不读取词库正文。
pub fn snapshot(dir: &Path) -> Vec<(PathBuf, Option<SystemTime>, u64)> {
    list(dir)
        .into_iter()
        .filter_map(|(_, path)| {
            let metadata = std::fs::metadata(&path).ok()?;
            Some((path, metadata.modified().ok(), metadata.len()))
        })
        .collect()
}

/// 列出目录里的词库文件（按文件名排序，同名只留优先扩展名的那个），返回 (文件名不含扩展名, 路径)。目录不存在就是空。
/// 以 `.` 开头的隐藏文件跳过：macOS 打包 / 拷贝带出的 `._*` 元数据不是词库。
pub fn list(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(String, usize, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?;
            if name.starts_with('.') {
                return None;
            }
            let extension = p.extension()?.to_str()?;
            let rank = EXTENSIONS.iter().position(|e| *e == extension)?;
            let stem = p.file_stem()?.to_str()?.to_owned();
            Some((stem, rank, p))
        })
        .collect();
    files.sort();
    files.dedup_by(|a, b| a.0 == b.0);
    files
        .into_iter()
        .map(|(stem, _, path)| (stem, path))
        .collect()
}

/// 加载没被关掉的词库：随包领域词库、下载目录词库、用户自定义导入词库。坏文件只记日志、跳过：一本词库坏了不能拖垮输入法。
///
/// 去重与版本规则由 [`select_extra_dictionaries`] 统一实现（桌面、iOS、Android 共用）：
/// - `download_dirs`：跳过残留 `base.qj`，与随包同名时遵循同一开关并按 `.qj` 版本择新；
/// - `custom_dirs`：用户自行导入的词库按自身开关加载（不因与随包同名或无版本号跳过），
///   保留 `general` 补充词库标记并与 `download_dirs` 同名副本以及随包 `general` 去重。
pub fn load(
    bundled_dir: Option<&Path>,
    custom_dirs: &[&Path],
    download_dirs: &[&Path],
    config: &DictionariesConfig,
) -> Vec<Dictionary> {
    let bundled = bundled_dir.map(list).unwrap_or_default();
    let downloads: Vec<(String, PathBuf)> = download_dirs.iter().flat_map(|d| list(d)).collect();
    let custom: Vec<(String, PathBuf)> = custom_dirs.iter().flat_map(|d| list(d)).collect();
    select_extra_dictionaries(
        bundled,
        downloads,
        custom,
        |id| config.is_enabled(id),
        |id| config.is_domain_enabled(id),
    )
    .into_iter()
    .filter_map(|item| open(&item.id, &item.path, item.secondary))
    .collect()
}

fn open(stem: &str, path: &Path, secondary: bool) -> Option<Dictionary> {
    match Dictionary::from_path(path) {
        Ok(mut dictionary) => {
            dictionary.set_secondary(secondary);
            tracing::info!(
                name = %dictionary.metadata().map_or(stem, |m| m.name.as_str()),
                file = %path.display(),
                entries = dictionary.len(),
                license = %dictionary.metadata().map_or("", |m| m.license.as_str()),
                "extra dictionary loaded"
            );
            Some(dictionary)
        }
        Err(error) => {
            tracing::warn!(file = %path.display(), %error, "failed to load extra dictionary, skipped");
            None
        }
    }
}

#[cfg(test)]
mod tests;
