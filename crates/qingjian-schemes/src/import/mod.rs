//! 导入与移除用户方案：校验描述与码表，安全落盘到 `<用户目录>/schemes/<id>/`。
//!
//! 移动端（Android / iOS）通过系统文件选择器把 `.toml` 或解压后的目录交到这里，
//! 压缩包解压留在平台壳侧完成，本 crate 只读本地路径、不引入压缩依赖。

mod error;
mod imported;
mod kind;

use std::io::Write as _;
use std::path::{Component, Path, PathBuf};

use qingjian_core::storage::write_atomic;
use qingjian_dictionary::CodeTable;

pub use self::error::SchemeImportError;
pub use self::imported::ImportedScheme;
pub use self::kind::SchemeKind;
use crate::{AUX_KIND, DESCRIPTOR, DIR, WUBI86, code, is_valid_id, shuangpin};

/// 导入单个 `.toml` 文件或方案目录到 `<user_dir>/schemes/<id>/`。
///
/// `source` 可以是：
/// - 单个双拼描述文件（`*.toml`）
/// - 含 `scheme.toml` 的目录
/// - 外层多套了一层目录的解压结果（自动忽略 `__MACOSX` 与隐藏项）
///
/// `id_hint` 可选；合法时优先采用，否则按目录名 / 文件名推导，推导不出时按名称或内容生成稳定的回退 id。
/// 用户目录里已有同 id 的方案时，种类与名称都相同才原地更新，否则换成带序号的 id，不盖掉原来那套。
pub fn import_scheme(
    user_dir: &Path,
    source: &Path,
    id_hint: Option<&str>,
) -> Result<ImportedScheme, SchemeImportError> {
    let resolved = resolve_source(source)?;
    let text = std::fs::read_to_string(&resolved.descriptor_path)?;
    let kind = detect_kind(&text)?;
    match kind {
        SchemeKind::Shuangpin => import_shuangpin(user_dir, &resolved, &text, id_hint),
        SchemeKind::Code => import_code(user_dir, &resolved, &text, id_hint),
    }
}

/// 移除 `<user_dir>/schemes/<id>/`。
pub fn remove_scheme(user_dir: &Path, id: &str) -> Result<(), SchemeImportError> {
    if !is_valid_id(id) {
        return Err(SchemeImportError::InvalidId(id.to_owned()));
    }
    let dir = user_dir.join(DIR).join(id);
    if !dir.is_dir() {
        return Err(SchemeImportError::NotFound(id.to_owned()));
    }
    std::fs::remove_dir_all(&dir)?;
    Ok(())
}

/// 定位后的导入来源：描述文件路径、所在根目录（单文件时为 `None`）与可用于推导 id 的名字。
struct ResolvedSource {
    descriptor_path: PathBuf,
    root_dir: Option<PathBuf>,
    source_name: Option<String>,
}

fn resolve_source(source: &Path) -> Result<ResolvedSource, SchemeImportError> {
    if source.is_file() {
        let stem = source
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.eq_ignore_ascii_case("scheme"))
            .map(ToOwned::to_owned);
        return Ok(ResolvedSource {
            descriptor_path: source.to_path_buf(),
            root_dir: None,
            source_name: stem,
        });
    }
    if !source.is_dir() {
        return Err(SchemeImportError::MissingDescriptor);
    }
    let direct = source.join(DESCRIPTOR);
    if direct.is_file() {
        let name = source
            .file_name()
            .and_then(|s| s.to_str())
            .map(ToOwned::to_owned);
        return Ok(ResolvedSource {
            descriptor_path: direct,
            root_dir: Some(source.to_path_buf()),
            source_name: name,
        });
    }
    // 压缩包常把方案多包一层目录（并附带 __MACOSX / .DS_Store），向下拆一层找 scheme.toml
    let children = visible_children(source)?;
    if children.len() == 1 {
        let only = &children[0];
        if only.is_dir() && only.join(DESCRIPTOR).is_file() {
            let name = only
                .file_name()
                .and_then(|s| s.to_str())
                .map(ToOwned::to_owned);
            return Ok(ResolvedSource {
                descriptor_path: only.join(DESCRIPTOR),
                root_dir: Some(only.clone()),
                source_name: name,
            });
        }
        if only.is_file()
            && only
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
        {
            return resolve_source(only);
        }
    }
    Err(SchemeImportError::MissingDescriptor)
}

fn visible_children(dir: &Path) -> Result<Vec<PathBuf>, SchemeImportError> {
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with('.') || name == "__MACOSX" {
            continue;
        }
        entries.push(path);
    }
    Ok(entries)
}

#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct KindProbe {
    #[serde(rename = "type")]
    kind: String,

    name: String,
}

fn detect_kind(text: &str) -> Result<SchemeKind, SchemeImportError> {
    let probe: KindProbe = toml::from_str(text)
        .map_err(|error| SchemeImportError::InvalidDescriptor(error.to_string()))?;
    match probe.kind.trim() {
        shuangpin::KIND => Ok(SchemeKind::Shuangpin),
        "" | code::KIND => Ok(SchemeKind::Code),
        AUX_KIND => Err(SchemeImportError::UnsupportedKind(AUX_KIND.to_owned())),
        other => Err(SchemeImportError::UnsupportedKind(other.to_owned())),
    }
}

fn import_shuangpin(
    user_dir: &Path,
    resolved: &ResolvedSource,
    text: &str,
    id_hint: Option<&str>,
) -> Result<ImportedScheme, SchemeImportError> {
    let descriptor: shuangpin::Descriptor = toml::from_str(text)
        .map_err(|error| SchemeImportError::InvalidDescriptor(error.to_string()))?;
    let id = derive_id(
        id_hint,
        resolved.source_name.as_deref(),
        &descriptor.name,
        text,
        SchemeKind::Shuangpin,
    );
    let id = free_id(user_dir, id, &descriptor.name, SchemeKind::Shuangpin);
    let entry =
        shuangpin::parse_entry(&id, descriptor).map_err(SchemeImportError::InvalidShuangpin)?;
    let target_dir = user_dir.join(DIR).join(&id);
    std::fs::create_dir_all(&target_dir)?;
    write_atomic(&target_dir.join(DESCRIPTOR), |w| {
        w.write_all(text.as_bytes())
    })?;
    Ok(ImportedScheme {
        id: entry.id,
        label: entry.label,
        kind: SchemeKind::Shuangpin,
        entries: 0,
    })
}

fn import_code(
    user_dir: &Path,
    resolved: &ResolvedSource,
    text: &str,
    id_hint: Option<&str>,
) -> Result<ImportedScheme, SchemeImportError> {
    let root_dir = resolved
        .root_dir
        .as_deref()
        .ok_or(SchemeImportError::MissingTable)?;
    let descriptor: code::Descriptor = toml::from_str(text)
        .map_err(|error| SchemeImportError::InvalidDescriptor(error.to_string()))?;
    let relative_table = validate_relative_table_path(&descriptor.table)?;
    let source_table = root_dir.join(&relative_table);
    if !source_table.is_file() {
        return Err(SchemeImportError::MissingTable);
    }
    // 防止符号链接跳出方案目录
    let canonical_root = std::fs::canonicalize(root_dir)?;
    let canonical_table = std::fs::canonicalize(&source_table)?;
    if !canonical_table.starts_with(&canonical_root) {
        return Err(SchemeImportError::InvalidTablePath(descriptor.table));
    }
    let table = CodeTable::from_path(&canonical_table)
        .map_err(|error| SchemeImportError::InvalidTable(error.to_string()))?;
    if table.is_empty() {
        return Err(SchemeImportError::EmptyTable);
    }

    let id = derive_id(
        id_hint,
        resolved.source_name.as_deref(),
        &descriptor.name,
        text,
        SchemeKind::Code,
    );
    let id = free_id(user_dir, id, &descriptor.name, SchemeKind::Code);
    let label = match descriptor.name.trim() {
        "" => id.clone(),
        name => name.to_owned(),
    };

    let schemes_dir = user_dir.join(DIR);
    std::fs::create_dir_all(&schemes_dir)?;
    let staging = schemes_dir.join(format!(".{id}.importing"));
    if staging.exists() {
        std::fs::remove_dir_all(&staging)?;
    }
    std::fs::create_dir_all(&staging)?;

    let staged_table = staging.join(&relative_table);
    if let Some(parent) = staged_table.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if let Err(error) = std::fs::write(staging.join(DESCRIPTOR), text.as_bytes())
        .and_then(|()| std::fs::copy(&canonical_table, &staged_table).map(|_| ()))
    {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(error.into());
    }

    let final_dir = schemes_dir.join(&id);
    if final_dir.exists() {
        std::fs::remove_dir_all(&final_dir)?;
    }
    std::fs::rename(&staging, &final_dir)?;

    Ok(ImportedScheme {
        id,
        label,
        kind: SchemeKind::Code,
        entries: table.len(),
    })
}

fn validate_relative_table_path(raw: &str) -> Result<PathBuf, SchemeImportError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(SchemeImportError::InvalidTablePath(raw.to_owned()));
    }
    let path = Path::new(trimmed);
    let mut clean = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(SchemeImportError::InvalidTablePath(raw.to_owned()));
            }
        }
    }
    if clean.as_os_str().is_empty() {
        return Err(SchemeImportError::InvalidTablePath(raw.to_owned()));
    }
    Ok(clean)
}

fn is_valid_id_for(id: &str, kind: SchemeKind) -> bool {
    is_valid_id(id) && !(kind == SchemeKind::Shuangpin && id == WUBI86)
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_dash = false;
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() || lower == '_' {
            out.push(lower);
            last_dash = false;
        } else if matches!(lower, '-' | '.' | ' ') && !out.is_empty() && !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches(|c| c == '-' || c == '_').to_owned()
}

fn derive_id(
    id_hint: Option<&str>,
    source_name: Option<&str>,
    descriptor_name: &str,
    descriptor_text: &str,
    kind: SchemeKind,
) -> String {
    for candidate in [id_hint, source_name, Some(descriptor_name)]
        .into_iter()
        .flatten()
    {
        let cleaned = sanitize_id(candidate);
        if is_valid_id_for(&cleaned, kind) {
            return cleaned;
        }
    }
    let seed = if descriptor_name.trim().is_empty() {
        descriptor_text
    } else {
        descriptor_name.trim()
    };
    let hash = fnv1a_32(seed.as_bytes());
    format!("{}-{hash:06x}", kind.key(), hash = hash & 0x00ff_ffff)
}

/// 能写进去的 id：没被占用，或占着的就是这套方案；被别的方案占了就试 `<id>-2`、`<id>-3`……
fn free_id(user_dir: &Path, id: String, name: &str, kind: SchemeKind) -> String {
    let schemes = user_dir.join(DIR);
    let usable = |id: &str| {
        let dir = schemes.join(id);
        !dir.exists() || is_same_scheme(&dir.join(DESCRIPTOR), name, kind)
    };
    if usable(&id) {
        return id;
    }
    (2u32..)
        .map(|number| format!("{id}-{number}"))
        .find(|candidate| usable(candidate))
        .unwrap_or(id)
}

fn is_same_scheme(descriptor: &Path, name: &str, kind: SchemeKind) -> bool {
    let Ok(text) = std::fs::read_to_string(descriptor) else {
        return false;
    };
    detect_kind(&text).is_ok_and(|existing| existing == kind)
        && toml::from_str::<KindProbe>(&text)
            .is_ok_and(|existing| existing.name.trim() == name.trim())
}

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for &byte in bytes {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

#[cfg(test)]
mod tests;
