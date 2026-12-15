//! Windows 的字体文件清单：Segoe UI、微软雅黑、Yu Gothic、宋体扩展字、Segoe UI Symbol 与 Segoe UI Emoji（COLRv0）。

use std::path::PathBuf;

fn fonts_dir() -> PathBuf {
    std::env::var_os("WINDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("Fonts")
}

pub(super) fn ui_fonts() -> Vec<PathBuf> {
    vec![
        fonts_dir().join("segoeui.ttf"),
        fonts_dir().join("arial.ttf"),
    ]
}

/// Segoe UI 的其余字重（样式里要别的字重时用）：细、半细、半粗、粗、特粗各一个文件。
pub(super) fn ui_weight_fonts() -> Vec<PathBuf> {
    let dir = fonts_dir();
    [
        "segoeuil.ttf",
        "segoeuisl.ttf",
        "seguisb.ttf",
        "segoeuib.ttf",
        "seguibl.ttf",
    ]
    .into_iter()
    .map(|file| dir.join(file))
    .collect()
}

/// 中、日、韩字体（各有常规、粗、细几个文件）全部加载，运行中能随时换 locale；按 locale 用哪一版在 `cjk_region` 里挑。
/// 后面是扩展区汉字与符号的回退。
pub(super) fn script_fonts() -> Vec<PathBuf> {
    let dir = fonts_dir();
    let mut fonts: Vec<PathBuf> = [
        "msyh.ttc",
        "msyhbd.ttc",
        "msyhl.ttc",
        "msjh.ttc",
        "msjhbd.ttc",
        "msjhl.ttc",
        "YuGothR.ttc",
        "yugothm.ttc",
        "YuGothB.ttc",
        "YuGothL.ttc",
        "malgun.ttf",
        "malgunbd.ttf",
        "malgunsl.ttf",
    ]
    .map(|file| dir.join(file))
    .into();
    // 生僻字不都在雅黑与游ゴシック里；缺少这些可选系统字体时，加载方照常跳过。
    fonts.extend(["simsunb.ttf", "SimsunExtG.ttf"].map(|file| dir.join(file)));
    // ➤ 这类装饰符号雅黑与 Segoe UI 都没有，不加它就画成方块（#856）
    fonts.push(dir.join("seguisym.ttf"));
    fonts
}

pub(super) fn emoji_fonts() -> Vec<PathBuf> {
    vec![fonts_dir().join("seguiemj.ttf")]
}
