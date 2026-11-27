//! HarmonyOS（OpenHarmony）的字体文件清单：系统字体在 `/system/fonts`，HarmonyOS NEXT 是 HarmonyOS Sans
//! 各语言一张面，emoji 是厂商的彩色 emoji 字体。文件名以真机为准，缺的跳过走回退，真机实测后收窄这份清单。

use std::path::PathBuf;

const SYSTEM_FONTS: &str = "/system/fonts";

fn system(names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| PathBuf::from(format!("{SYSTEM_FONTS}/{name}")))
        .collect()
}

/// 界面字体：Latin 那张 HarmonyOS Sans；老系统可能是 Noto Sans。
pub(super) fn ui_fonts() -> Vec<PathBuf> {
    system(&[
        "HarmonyOS_Sans.ttf",
        "HarmonyOS_Sans_SC.ttf",
        "NotoSans-Regular.ttf",
        "Roboto-Regular.ttf",
    ])
}

/// 界面字体的其余字重：HarmonyOS Sans 每个字重单独一个文件。
pub(super) fn ui_weight_fonts() -> Vec<PathBuf> {
    system(&["HarmonyOS_Sans_Bold.ttf", "HarmonyOS_Sans_SC_Bold.ttf"])
}

/// 汉字：简体一张面，繁体/日文回退另列；中日同形字按简体画（locale 回退由 cosmic-text 按 zh-CN 选）。
pub(super) fn script_fonts(_locale: &str) -> Vec<PathBuf> {
    system(&[
        "HarmonyOS_Sans_SC.ttf",
        "HarmonyOS_Sans_TC.ttf",
        "NotoSansCJK-Regular.ttc",
        "NotoSansSC-Regular.otf",
    ])
}

/// 彩色 emoji：鸿蒙系统带的 emoji 字体；COLRv1 / sbix 哪种能画要真机实测，
/// 画不出时壳按帧里的 `emoji` 下标在候选条上补绘（同安卓 #902）。
pub(super) fn emoji_fonts() -> Vec<PathBuf> {
    system(&[
        "HmEmojiColor.ttf",
        "HarmonyOS_Sans_Emoji.ttf",
        "NotoColorEmoji.ttf",
    ])
}
