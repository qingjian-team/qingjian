//! macOS 的字体文件清单。系统字体 SF 与 PingFang 不在 `/Library/Fonts`，路径是系统私有位置，版本升级可能挪，所以每个角色给几个候选。

use std::path::PathBuf;

const SYSTEM_FONTS: &str = "/System/Library/Fonts";

/// 界面字体：SF Pro（文件名 SFNS，字族名 `.SF NS`）。
pub(super) fn ui_fonts() -> Vec<PathBuf> {
    vec![
        PathBuf::from(format!("{SYSTEM_FONTS}/SFNS.ttf")),
        PathBuf::from(format!("{SYSTEM_FONTS}/Helvetica.ttc")),
    ]
}

/// 界面字体的其余字重：SF 是可变字体、苹方是多字重集合，不用另加文件。
pub(super) fn ui_weight_fonts() -> Vec<PathBuf> {
    Vec::new()
}

/// 中、日、韩字体全部加载，运行中能随时换 locale；按 locale 用哪一版在 `cjk_region` 里挑，挑剩的照常当回退。
pub(super) fn script_fonts() -> Vec<PathBuf> {
    let mut fonts = pingfang_paths();
    // 前两个是 PingFang 找不到或画不出（见 `drawable`）时的简体兜底，后两个是日文、韩文
    for file in [
        "Hiragino Sans GB.ttc",
        "Supplemental/Songti.ttc",
        "ヒラギノ角ゴシック W4.ttc",
        "AppleSDGothicNeo.ttc",
    ] {
        fonts.push(PathBuf::from(format!("{SYSTEM_FONTS}/{file}")));
    }
    fonts
}

pub(super) fn emoji_fonts() -> Vec<PathBuf> {
    vec![PathBuf::from(format!(
        "{SYSTEM_FONTS}/Apple Color Emoji.ttc"
    ))]
}

/// PingFang.ttc 在系统资产目录里，目录名带哈希，要扫一层找出来；找不到退回 FontServices 里的 UI 版。
fn pingfang_paths() -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Ok(assets) = std::fs::read_dir("/System/Library/AssetsV2") {
        for bucket in assets.flatten() {
            if !bucket
                .file_name()
                .to_string_lossy()
                .starts_with("com_apple_MobileAsset_Font")
            {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(bucket.path()) else {
                continue;
            };
            for asset in entries.flatten() {
                let candidate = asset.path().join("AssetData/PingFang.ttc");
                if candidate.is_file() {
                    found.push(candidate);
                }
            }
        }
    }
    found.push(PathBuf::from(
        "/System/Library/PrivateFrameworks/FontServices.framework/Versions/A/Resources/Reserved/PingFangUI.ttc",
    ));
    found
}
