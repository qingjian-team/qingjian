//! Linux 与 FreeBSD 的字体文件查找：
//! 1. 先查常见发行版（Debian / Ubuntu、Arch、Fedora、FreeBSD）的固定路径（快路径，零子进程）；
//! 2. 命中不了时调用 `fc-match` 按 fontconfig 规则回退到系统 `sans-serif` / CJK / `emoji`；
//! 3. 连 `fc-match` 也没有的极简环境，扫描标准字体目录挑选可用的无衬线 / 中文字体兜底。

#![cfg_attr(not(any(target_os = "linux", target_os = "freebsd")), allow(dead_code))]

use std::path::{Path, PathBuf};
use std::process::Command;

/// 兜底扫描标准字体目录时的最大递归深度。
const MAX_SCAN_DEPTH: usize = 4;

const UI_STATIC: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto-vf/NotoSans[wght].ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/local/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/local/share/fonts/dejavu/DejaVuSans.ttf",
];

const UI_WEIGHT_STATIC: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/noto/NotoSans-Bold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
    "/usr/local/share/fonts/noto/NotoSans-Bold.ttf",
];

const SCRIPT_STATIC: &[&str] = &[
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-vf-fonts/NotoSansCJK-VF.ttc",
    "/usr/share/fonts/google-noto-sans-cjk-fonts/NotoSansCJK-Regular.ttc",
    "/usr/local/share/fonts/noto/NotoSansCJKsc-Regular.otf",
];

const EMOJI_STATIC: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/noto/NotoColorEmoji.ttf",
    "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
    "/usr/local/share/fonts/noto/NotoColorEmoji.ttf",
];

pub(super) fn ui_fonts() -> Vec<PathBuf> {
    resolve_fonts(UI_STATIC, &[("sans-serif", 3), ("sans", 2)], || {
        scan_dirs_for_ui(&standard_font_dirs())
    })
}

pub(super) fn ui_weight_fonts() -> Vec<PathBuf> {
    resolve_fonts(UI_WEIGHT_STATIC, &[("sans-serif:weight=bold", 2)], Vec::new)
}

pub(super) fn script_fonts() -> Vec<PathBuf> {
    resolve_fonts(
        SCRIPT_STATIC,
        &[
            ("sans-serif:lang=zh-cn", 2),
            ("sans-serif:lang=zh-tw", 1),
            ("sans-serif:lang=zh-hk", 1),
            ("sans-serif:lang=ja", 1),
        ],
        || scan_dirs_for_cjk(&standard_font_dirs()),
    )
}

pub(super) fn emoji_fonts() -> Vec<PathBuf> {
    resolve_fonts(EMOJI_STATIC, &[("emoji", 2)], Vec::new)
}

/// 常见路径里已有任一文件就直接返回（快路径）；否则按 fontconfig 查 `fc-match`，仍无结果再扫标准字体目录。
fn resolve_fonts(
    static_paths: &[&str],
    fc_queries: &[(&str, usize)],
    scan_fallback: impl FnOnce() -> Vec<PathBuf>,
) -> Vec<PathBuf> {
    let paths: Vec<PathBuf> = static_paths.iter().map(PathBuf::from).collect();
    if paths.iter().any(|path| path.is_file()) {
        return paths;
    }

    let mut resolved: Vec<PathBuf> = Vec::new();
    for &(pattern, limit) in fc_queries {
        for path in fc_match_files(pattern, limit) {
            if !resolved.contains(&path) {
                resolved.push(path);
            }
        }
    }
    if resolved.is_empty() {
        resolved = scan_fallback();
    }
    if !resolved.is_empty() {
        tracing::debug!(
            queries = ?fc_queries.iter().map(|(q, _)| *q).collect::<Vec<_>>(),
            found = resolved.len(),
            "resolved Linux fonts via fallback"
        );
        // 动态找到的排在前面，静态清单留着供报错诊断列出尝试过的路径
        for path in paths {
            if !resolved.contains(&path) {
                resolved.push(path);
            }
        }
        return resolved;
    }
    paths
}

/// 调 `fc-match -s -f '%{file}\n' <pattern>` 取前 `limit` 个可缩放字体文件（跳过位图 `.pcf` / `.bdf`）。
fn fc_match_files(pattern: &str, limit: usize) -> Vec<PathBuf> {
    let Ok(output) = Command::new("fc-match")
        .args(["-s", "-f", "%{file}\n", pattern])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_fc_match_output(&stdout, limit)
}

/// 解析 `fc-match -s -f '%{file}\n'` 输出，过滤掉非矢量字体与不存在的路径并去重。
fn parse_fc_match_output(output: &str, limit: usize) -> Vec<PathBuf> {
    let mut results = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let path = PathBuf::from(trimmed);
        if is_scalable_font(&path) && path.is_file() && !results.contains(&path) {
            results.push(path);
            if results.len() >= limit {
                break;
            }
        }
    }
    results
}

/// `fontdb` / `swash` 支持的矢量字体扩展名（排除 X11 位图字体 `.pcf.gz`、`.bdf` 等）。
fn is_scalable_font(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("ttf")
                || ext.eq_ignore_ascii_case("otf")
                || ext.eq_ignore_ascii_case("ttc")
        })
}

fn standard_font_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/fonts"),
        PathBuf::from("/usr/local/share/fonts"),
    ];
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(xdg).join("fonts"));
    } else if let Some(home) = std::env::var_os("HOME") {
        dirs.push(PathBuf::from(&home).join(".local/share/fonts"));
        dirs.push(PathBuf::from(home).join(".fonts"));
    }
    dirs
}

/// 兜底扫描标准字体目录挑选 UI 字体：优先文件名含 `sans` 且非粗斜体的常规无衬线，其次任意矢量字体。
fn scan_dirs_for_ui(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let files = collect_scalable_fonts(dirs);
    let mut preferred = Vec::new();
    let mut sans_any = Vec::new();
    let mut other = Vec::new();
    for path in files {
        let lower = file_name_lower(&path);
        let is_sans = lower.contains("sans");
        let is_regular = !lower.contains("bold")
            && !lower.contains("italic")
            && !lower.contains("oblique")
            && !lower.contains("mono")
            && !lower.contains("emoji");
        if is_sans && is_regular {
            preferred.push(path);
        } else if is_sans && !lower.contains("emoji") {
            sans_any.push(path);
        } else if !lower.contains("emoji") {
            other.push(path);
        }
    }
    preferred
        .into_iter()
        .chain(sans_any)
        .chain(other)
        .take(3)
        .collect()
}

/// 兜底扫描标准字体目录挑选中文字体（识别 Noto CJK / 思源黑体 / 文泉驿 / 更纱黑体等常见命名）。
fn scan_dirs_for_cjk(dirs: &[PathBuf]) -> Vec<PathBuf> {
    collect_scalable_fonts(dirs)
        .into_iter()
        .filter(|path| {
            let lower = file_name_lower(path);
            ["cjk", "sourcehan", "wqy", "wenquanyi", "sarasa", "han"]
                .iter()
                .any(|kw| lower.contains(kw))
        })
        .take(4)
        .collect()
}

fn file_name_lower(path: &Path) -> String {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default()
}

fn collect_scalable_fonts(dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in dirs {
        walk_fonts(dir, 0, &mut out);
    }
    out.sort();
    out.dedup();
    out
}

fn walk_fonts(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_SCAN_DEPTH {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk_fonts(&path, depth + 1, out);
        } else if path.is_file() && is_scalable_font(&path) {
            out.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("bamboo-slip-linux-fonts-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_fc_match_filters_bitmap_duplicates_and_respects_limit() {
        let root = scratch("fc-match");
        let bitmap = root.join("fixed.pcf.gz");
        let sans = root.join("LiberationSans-Regular.ttf");
        let cjk = root.join("SourceHanSansSC-Regular.otf");
        let extra = root.join("DejaVuSans.ttf");
        for file in [&bitmap, &sans, &cjk, &extra] {
            std::fs::write(file, b"stub").unwrap();
        }
        let missing = root.join("MissingSans.ttf");
        let output = format!(
            "\n{}\n{}\n{}\n{}\n{}\n{}\n",
            bitmap.display(),
            missing.display(),
            sans.display(),
            sans.display(),
            cjk.display(),
            extra.display()
        );

        let parsed = parse_fc_match_output(&output, 2);
        assert_eq!(parsed, vec![sans, cjk]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn directory_scan_prefers_regular_sans_and_detects_cjk_fonts() {
        let root = scratch("scan");
        let nested = root.join("custom/cjk");
        std::fs::create_dir_all(&nested).unwrap();
        let bold = root.join("LiberationSans-Bold.ttf");
        let regular = root.join("LiberationSans-Regular.ttf");
        let emoji = root.join("Twemoji.ttf");
        let cjk = nested.join("wqy-microhei.ttc");
        for file in [&bold, &regular, &emoji, &cjk] {
            std::fs::write(file, b"stub").unwrap();
        }

        let ui = scan_dirs_for_ui(std::slice::from_ref(&root));
        assert_eq!(ui.first(), Some(&regular));
        assert!(!ui.contains(&emoji));

        let scripts = scan_dirs_for_cjk(std::slice::from_ref(&root));
        assert_eq!(scripts, vec![cjk]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
