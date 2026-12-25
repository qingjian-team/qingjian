//! 「外观」页的 `.qjt` / `.zip` 主题包导入：从标准 ZIP 归档安全解出主题文件、校验 `theme.json` 与主题 id 后
//! 原子装入用户主题目录（`<数据目录>/themes/<id>/`），并立刻切到新主题。

mod archive;
mod error;
pub mod gallery;
mod staging;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use qingjian_render::{Theme, ThemeLibrary};
use qingjian_update::Version;

use self::archive::{extract_entry, open, read_bounded, resolve_layout};
use self::error::ImportError;
use self::staging::Staging;
use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::jobs::update_check::VERSION;
use crate::system::paths;

/// 消息挂在主题行下面。
const SLOT: &str = "themes";

/// 单个主题包最大体积（主题仓库投稿上限是 5 MiB，这里留一倍余量）。
const MAX_ARCHIVE_BYTES: usize = 10 * 1024 * 1024;

/// 解压后的总字节上限，逐条目扣减，防 zip bomb。
const MAX_UNCOMPRESSED_BYTES: usize = 20 * 1024 * 1024;

/// 同一进程里连着导入时让临时目录名不撞。
static STAGING_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ImportedTheme {
    pub id: String,

    /// `meta.name`，导入成功的提示里显示。
    pub name: String,
}

impl Settings {
    pub(super) fn import_theme(&mut self) {
        let Some(themes_dir) = paths::themes_dir() else {
            self.notice = Some((SLOT, tr("appearance.theme_dir_unavailable").to_owned()));
            return;
        };
        let Some(source) = self
            .file_dialog()
            .set_title(tr("appearance.import_theme_title"))
            .add_filter(tr("appearance.theme_filter"), &["qjt", "zip"])
            .add_filter(tr("import.all_files"), &["*"])
            .pick_file()
        else {
            return;
        };
        match import_theme_archive(&source, &themes_dir) {
            Ok(imported) => {
                tracing::info!(id = imported.id, "theme imported");
                self.reload_themes();
                self.previews.borrow_mut().clear_theme(&imported.id);
                self.migrate_legacy_font();
                self.write("general", "theme", imported.id.clone());
                self.notice = Some((
                    SLOT,
                    tr_args("appearance.theme_imported", &[("name", &imported.name)]),
                ));
            }
            Err(error) => {
                tracing::warn!(reason = error.reason(), ?error, "theme import failed");
                self.notice = Some((
                    SLOT,
                    tr_args("appearance.theme_import_failed", &[("error", &error)]),
                ));
            }
        }
    }
}

/// 校验并解压一个主题包到 `themes_dir/<id>/`，返回导入后的主题 id 与显示名。
/// 同 id 的用户主题整个换掉（旧文件不残留）。
fn import_theme_archive(archive: &Path, themes_dir: &Path) -> Result<ImportedTheme, ImportError> {
    let bytes = read_bounded(archive, MAX_ARCHIVE_BYTES)?;
    let (mut zip, entries) = open(&bytes)?;
    let layout = resolve_layout(&entries)?;

    fs::create_dir_all(themes_dir).map_err(ImportError::Write)?;
    let nonce = format!(
        "{}-{}",
        std::process::id(),
        STAGING_SEQ.fetch_add(1, Ordering::Relaxed)
    );
    let staging = Staging::new(themes_dir.join(format!(".import-{nonce}")))?;

    let mut remaining = MAX_UNCOMPRESSED_BYTES;
    for (entry, rel_path) in layout {
        let content = extract_entry(&mut zip, entry, remaining)?;
        remaining -= content.len();
        let target = staging.path().join(&rel_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(ImportError::Write)?;
        }
        fs::write(&target, content).map_err(ImportError::Write)?;
    }

    if let Some(required) = Theme::min_qingjian_in_dir(staging.path()) {
        check_min_qingjian(&required, VERSION)?;
    }
    let theme = Theme::from_dir(staging.path(), false)
        .map_err(|error| ImportError::ThemeJson(error.to_string()))?;
    if let Some(problem) = theme.invalid_conditions().into_iter().next() {
        return Err(ImportError::ThemeJson(problem));
    }
    if ThemeLibrary::validate_user_id(theme.id()).is_err() {
        return Err(ImportError::Id(theme.id().to_owned()));
    }

    let id = theme.id().to_owned();
    let name = theme.name().to_owned();
    install_dir(staging.path(), &themes_dir.join(&id), &nonce)?;
    staging.disarm();
    Ok(ImportedTheme { id, name })
}

/// 主题写的最低版本（`meta.min_qingjian`）高于正在运行的青简时拒绝导入。
/// 只比主、次、补丁三段：`0.4.2-dev` 是 0.4.2 的开发版，已经有 0.4.2 的写法，算满足 `0.4.2`。
fn check_min_qingjian(required: &str, running: &str) -> Result<(), ImportError> {
    let wanted = Version::parse(required).ok_or_else(|| {
        ImportError::ThemeJson(format!(
            "meta.min_qingjian {required:?} is not a version like 0.4.2"
        ))
    })?;
    let release = running.split(['-', '+']).next().unwrap_or(running);
    match Version::parse(release) {
        Some(current) if current < wanted => Err(ImportError::NeedsNewer(required.to_owned())),
        _ => Ok(()),
    }
}

/// 换上新主题目录：已有同名用户主题时先挪到临时备份，换不上就挪回去。
fn install_dir(staging: &Path, dest: &Path, nonce: &str) -> Result<(), ImportError> {
    if !dest.exists() {
        return fs::rename(staging, dest).map_err(ImportError::Write);
    }
    let backup = dest.with_file_name(format!(".backup-{nonce}"));
    fs::rename(dest, &backup).map_err(ImportError::Write)?;
    if let Err(error) = fs::rename(staging, dest) {
        let _ = fs::rename(&backup, dest);
        return Err(ImportError::Write(error));
    }
    let _ = fs::remove_dir_all(&backup);
    Ok(())
}
