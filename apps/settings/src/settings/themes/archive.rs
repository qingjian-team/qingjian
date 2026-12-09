//! 主题包（标准 ZIP）的条目清点与解压，解析交给 `zip`（只开 deflate）。
//! 这里只加主题包自己的规矩：路径不合规、符号链接、加密条目直接拒收，条目数与解压后体积有上限（防 zip bomb）。

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

use super::error::ImportError;

/// 归档里允许的最多条目数。
const MAX_ENTRIES: usize = 128;

pub(super) type Archive<'a> = ZipArchive<Cursor<&'a [u8]>>;

/// 要解出的一个文件条目。
pub(super) struct ZipEntry {
    /// 在归档里的序号，解压时按它取。
    index: usize,

    pub(super) name: String,
}

/// 读整个文件，超过 `limit` 字节就报错（多读一个字节判断，不先 `stat`）。
pub(super) fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>, ImportError> {
    let file = fs::File::open(path).map_err(ImportError::Read)?;
    let mut buf = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(ImportError::Read)?;
    if buf.len() > limit {
        return Err(ImportError::TooLarge(limit / 1024 / 1024));
    }
    Ok(buf)
}

/// 打开归档并列出要解出的文件条目（跳过目录与 macOS 打包带的元数据）。
pub(super) fn open(bytes: &[u8]) -> Result<(Archive<'_>, Vec<ZipEntry>), ImportError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(invalid)?;
    if archive.len() > MAX_ENTRIES {
        return Err(ImportError::Invalid("too many entries".to_owned()));
    }
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let file = archive.by_index_raw(index).map_err(invalid)?;
        let name = file.name().map_err(invalid)?.into_owned();
        if file.is_dir() || is_ignored_metadata(&name) {
            continue;
        }
        if file.is_symlink() {
            return Err(ImportError::UnsafePath(name));
        }
        if file.encrypted() {
            return Err(ImportError::Invalid("encrypted entry".to_owned()));
        }
        validate_entry_name(&name)?;
        entries.push(ZipEntry { index, name });
    }
    if entries.is_empty() {
        return Err(ImportError::NoThemeJson);
    }
    Ok((archive, entries))
}

/// macOS 压缩文件夹时带上的 `__MACOSX/`、`.DS_Store` 与 `._*`。
fn is_ignored_metadata(name: &str) -> bool {
    name.starts_with("__MACOSX/")
        || name
            .rsplit('/')
            .next()
            .is_some_and(|base| base == ".DS_Store" || base.starts_with("._"))
}

/// 比 `enclosed_name` 更严：不合规的路径整包拒收，不改写成别的路径再解。
fn validate_entry_name(name: &str) -> Result<(), ImportError> {
    let bad_char = name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0');
    let bad_segment = name
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..");
    if bad_char || bad_segment {
        return Err(ImportError::UnsafePath(name.to_owned()));
    }
    Ok(())
}

/// 兼容两种打包方式：`<主题目录>/theme.json`（官网与压整个文件夹）或根目录直接放 `theme.json`。
/// 返回每个条目与它在主题目录里的相对路径。
pub(super) fn resolve_layout(
    entries: &[ZipEntry],
) -> Result<Vec<(&ZipEntry, PathBuf)>, ImportError> {
    if entries.iter().any(|entry| entry.name == "theme.json") {
        return Ok(entries
            .iter()
            .map(|entry| (entry, PathBuf::from(&entry.name)))
            .collect());
    }
    let prefix = entries
        .first()
        .and_then(|entry| entry.name.split_once('/'))
        .map(|(prefix, _)| format!("{prefix}/"))
        .ok_or(ImportError::NoThemeJson)?;
    let stripped = entries
        .iter()
        .map(|entry| {
            entry
                .name
                .strip_prefix(&prefix)
                .map(|rel| (entry, PathBuf::from(rel)))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(ImportError::NoThemeJson)?;
    if !stripped
        .iter()
        .any(|(_, rel)| rel.as_os_str() == "theme.json")
    {
        return Err(ImportError::NoThemeJson);
    }
    Ok(stripped)
}

/// 解出一个条目；解压后超过 `max_bytes` 就报错。读到末尾时 `zip` 会核对 CRC-32。
pub(super) fn extract_entry(
    archive: &mut Archive<'_>,
    entry: &ZipEntry,
    max_bytes: usize,
) -> Result<Vec<u8>, ImportError> {
    let file = archive.by_index(entry.index).map_err(invalid)?;
    let mut out = Vec::new();
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|error| ImportError::Invalid(error.to_string()))?;
    if out.len() > max_bytes {
        return Err(ImportError::Invalid(
            "uncompressed size over limit".to_owned(),
        ));
    }
    Ok(out)
}

fn invalid(error: zip::result::ZipError) -> ImportError {
    ImportError::Invalid(error.to_string())
}
