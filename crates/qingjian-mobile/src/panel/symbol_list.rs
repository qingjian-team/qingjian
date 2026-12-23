//! 用户自定义的符号列表：九宫格左侧标点（#1017）与符号面板「常用」（#1198）的解析、缺省内容与上限。
//! 设置页要用的缺省、上限与快捷添加的候选由 [`symbol_presets_json`] 一并给出，各端不另写一份。

use std::collections::HashSet;

use qingjian_core::{PanelGroup, common_items};
use serde::Serialize;

use crate::layout::NINE_KEY_SIDE_PUNCT_FULL;

/// 九宫格左侧栏自定义标点条目上限。
pub const MAX_NINE_KEY_PUNCT_ITEMS: usize = 24;

/// 符号面板「常用」自定义条目上限。
pub const MAX_COMMON_SYMBOL_ITEMS: usize = 64;

/// 自定义「常用」从内置顺序最前面的几个改起，正好是面板第一屏（6 列 4 行）；内置的有几百个，其余的在别的分类里都有。
const COMMON_DEFAULT_ITEMS: usize = 24;

/// 设置页「快捷添加」里九宫格左侧标点的候选。
const NINE_KEY_QUICK: [&str; 24] = [
    "，", "。", "？", "！", "、", "：", "…", "；", "（", "）", "「", "」", "【", "】", "《", "》",
    "~", "—", "-", "/", "@", "#", "%", "*",
];

/// 设置页「快捷添加」里「常用」符号的候选。
const COMMON_QUICK: [&str; 32] = [
    "，", "。", "？", "！", "、", "：", "；", "…", "（", "）", "【", "】", "「", "」", "《", "》",
    "“", "”", "——", "·", "~", "@", "#", "%", "→", "←", "✓", "×", "★", "☆", "℃", "¥",
];

/// 一种符号列表给设置页的资料。
#[derive(Serialize)]
struct SymbolPreset {
    /// 还没自定义时，设置页从这些改起。
    defaults: Vec<String>,

    /// 「快捷添加」的候选。
    quick: Vec<&'static str>,

    max: usize,
}

#[derive(Serialize)]
struct SymbolPresets {
    nine_key: SymbolPreset,
    common: SymbolPreset,
}

/// 两种符号列表的缺省内容、快捷添加候选与上限，JSON 对象 `{nine_key, common}`。
pub fn symbol_presets_json() -> String {
    let presets = SymbolPresets {
        nine_key: SymbolPreset {
            defaults: NINE_KEY_SIDE_PUNCT_FULL.map(str::to_owned).to_vec(),
            quick: NINE_KEY_QUICK.to_vec(),
            max: MAX_NINE_KEY_PUNCT_ITEMS,
        },
        common: SymbolPreset {
            defaults: common_items(PanelGroup::Symbols, &[])
                .into_iter()
                .take(COMMON_DEFAULT_ITEMS)
                .collect(),
            quick: COMMON_QUICK.to_vec(),
            max: MAX_COMMON_SYMBOL_ITEMS,
        },
    };
    serde_json::to_string(&presets).unwrap_or_default()
}

/// 解析宿主传入的符号列表（优先 JSON 字符串数组，兼容按空白/换行分隔），去空、去重并按上限截断。
pub fn parse_symbol_list(raw: Option<&str>, max_items: usize) -> Vec<String> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    let parsed: Vec<String> = if raw.starts_with('[') {
        serde_json::from_str::<Vec<String>>(raw).unwrap_or_default()
    } else {
        raw.split_whitespace().map(str::to_owned).collect()
    };
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(parsed.len().min(max_items));
    for item in parsed {
        let trimmed = item.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_owned()) {
            out.push(trimmed.to_owned());
            if out.len() >= max_items {
                break;
            }
        }
    }
    out
}
