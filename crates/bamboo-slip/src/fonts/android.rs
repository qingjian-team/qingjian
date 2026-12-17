//! Android 的字体文件清单：AOSP 在 `/system/fonts` 放 Roboto、Noto CJK 与 Noto 彩色 emoji，厂商机型一般也保留这几个文件。
//! 厂商自带的界面字体不在这里；以后读 `/system/etc/fonts.xml` 再补。

use std::path::PathBuf;

const SYSTEM_FONTS: &str = "/system/fonts";

fn system(names: &[&str]) -> Vec<PathBuf> {
    names
        .iter()
        .map(|name| PathBuf::from(format!("{SYSTEM_FONTS}/{name}")))
        .collect()
}

/// 界面字体：新版 Roboto 是可变字体，老版本才有单独的 Regular。
pub(super) fn ui_fonts() -> Vec<PathBuf> {
    system(&[
        "Roboto-Regular.ttf",
        "RobotoStatic-Regular.ttf",
        "DroidSans.ttf",
    ])
}

/// 界面字体的其余字重：可变字体不用另加；老版本的 Roboto 才分文件。
pub(super) fn ui_weight_fonts() -> Vec<PathBuf> {
    system(&["Roboto-Bold.ttf", "RobotoStatic-Bold.ttf"])
}

/// 汉字与系统符号：Noto Sans CJK 含简繁日韩，加载后只留 locale 那一张（见 `cjk_region`）；
/// 优先选用主 CJK 字体，不重复加载两套 CJK；符号子集仅保留符号面板所需的精简集合。
pub(super) fn script_fonts() -> Vec<PathBuf> {
    let mut list = Vec::new();
    for cjk in ["NotoSansCJK-Regular.ttc", "NotoSansSC-Regular.otf"] {
        let p = PathBuf::from(format!("{SYSTEM_FONTS}/{cjk}"));
        if p.is_file() {
            list.push(p);
            break;
        }
    }
    list.extend(system(&[
        "NotoSansSymbols-Regular-Subsetted.ttf",
        "NotoSansSymbols-Regular-Subsetted2.ttf",
        "NotoSansSymbols-Regular.ttf",
        "NotoSansSymbols2-Regular.ttf",
        "NotoSansMath-Regular.ttf",
    ]));
    list
}

/// 彩色 emoji：Android 13+ 主表情是 COLRv1（NotoColorEmoji.ttf），有主文件就跳过旧版 Legacy，
/// 国旗拆在单独的 CBDT 文件（NotoColorEmojiFlags.ttf）。
pub(super) fn emoji_fonts() -> Vec<PathBuf> {
    let mut list = Vec::new();
    for primary in ["NotoColorEmoji.ttf", "NotoColorEmojiLegacy.ttf"] {
        let p = PathBuf::from(format!("{SYSTEM_FONTS}/{primary}"));
        if p.is_file() {
            list.push(p);
            break;
        }
    }
    list.extend(system(&["NotoColorEmojiFlags.ttf"]));
    list
}
