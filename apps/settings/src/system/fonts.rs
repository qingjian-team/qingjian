//! 本机装的字族：名字给字体下拉框列出来，文件给候选窗预览加载。按名字表读，不加载字形；第一次用到时才扫。

#[cfg(not(windows))]
use std::collections::HashMap;
use std::path::PathBuf;
#[cfg(not(windows))]
use std::sync::OnceLock;

/// 字族名，排好序、去掉重复与系统私用的（`.` 开头）。
pub fn families() -> Vec<String> {
    let mut names = scan();
    names.retain(|name| !name.starts_with('.'));
    names.sort();
    names.dedup();
    names
}

#[cfg(windows)]
fn scan() -> Vec<String> {
    bamboo_slip::system_fonts::families()
}

#[cfg(not(windows))]
fn scan() -> Vec<String> {
    installed().keys().cloned().collect()
}

/// 字族 `name` 的字体文件；没装为空。
#[cfg(windows)]
pub fn family_files(name: &str) -> Vec<PathBuf> {
    bamboo_slip::system_fonts::family_files(name)
}

/// 字族 `name` 的字体文件；没装为空。
#[cfg(not(windows))]
pub fn family_files(name: &str) -> Vec<PathBuf> {
    installed().get(name).cloned().unwrap_or_default()
}

/// 字族名 → 字体文件。
#[cfg(not(windows))]
fn installed() -> &'static HashMap<String, Vec<PathBuf>> {
    use cosmic_text::fontdb::{Database, Source};

    static INSTALLED: OnceLock<HashMap<String, Vec<PathBuf>>> = OnceLock::new();
    INSTALLED.get_or_init(|| {
        let mut db = Database::new();
        for dir in directories() {
            db.load_fonts_dir(dir);
        }
        let mut installed: HashMap<String, Vec<PathBuf>> = HashMap::new();
        for face in db.faces() {
            let Some((name, _)) = face.families.first() else {
                continue;
            };
            let path = match &face.source {
                Source::File(path) | Source::SharedFile(path, _) => path,
                Source::Binary(_) => continue,
            };
            let files = installed.entry(name.clone()).or_default();
            if !files.contains(path) {
                files.push(path.clone());
            }
        }
        installed
    })
}

#[cfg(not(windows))]
fn directories() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut dirs: Vec<PathBuf> = if cfg!(target_os = "macos") {
        ["/System/Library/Fonts", "/Library/Fonts"]
            .iter()
            .map(PathBuf::from)
            .collect()
    } else {
        ["/usr/share/fonts", "/usr/local/share/fonts"]
            .iter()
            .map(PathBuf::from)
            .collect()
    };
    if let Some(home) = home {
        if cfg!(target_os = "macos") {
            dirs.push(home.join("Library/Fonts"));
        } else {
            dirs.push(home.join(".local/share/fonts"));
            dirs.push(home.join(".fonts"));
        }
    }
    if cfg!(target_os = "macos") {
        dirs.extend(downloaded_by_macos());
    }
    dirs
}

/// macOS 按需下载的系统字体（楷体、圆体、苹方等）放在单独的资源目录里，目录名末尾带版本号。
#[cfg(not(windows))]
fn downloaded_by_macos() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir("/System/Library/AssetsV2") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("com_apple_MobileAsset_Font")
        })
        .map(|entry| entry.path())
        .collect()
}
