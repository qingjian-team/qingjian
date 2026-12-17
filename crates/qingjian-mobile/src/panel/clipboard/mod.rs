//! 剪贴板、常用语与拆词（滑动连选）全自绘面板：
//! - 剪贴板 / 常用语共用顶栏页签，读写 `qingjian_learning::ClipboardHistory` 与 `PhraseBook`；
//! - 剪贴板支持点卡片上屏、展开操作（存为常用语 / 拆词 / 删除）、左滑出红底删除、右上角二次确认清空；
//! - 常用语支持分组切换、点卡片上屏、展开操作（移至首位 / 删除）；
//! - 拆词面板把一段文字流式切成可点选/横滑连选的芯片（空白显示 `␣`/`↵`），底栏 全选 / 复制 / 完成。

pub(in crate::panel) mod accessibility;
pub(in crate::panel) mod clip_card;
pub(in crate::panel) mod data;
pub(in crate::panel) mod draw;
pub(in crate::panel) mod hit;
pub(in crate::panel) mod layout;
pub(in crate::panel) mod phrase_card;

use bamboo_slip::Color;
use qingjian_learning::{ClipboardHistory, DEFAULT_GROUP, PhraseBook};
use std::path::Path;

/// 记入一条新的剪贴板文本；返回是否有变更。
pub fn add_clip_entry(user_dir: Option<&Path>, text: &str) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    let mut history = ClipboardHistory::open(dir);
    history.add(text).unwrap_or(false)
}

/// 记入一条新的剪贴板图片（原始图片字节与扩展名如 `"png"`/`"jpg"`）；返回是否有变更。
pub fn add_clip_image_entry(user_dir: Option<&Path>, bytes: &[u8], extension: &str) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    if bytes.is_empty() {
        return false;
    }
    let mut history = ClipboardHistory::open(dir);
    history.add_image(bytes, extension).unwrap_or(false)
}

/// 修改第 `index` 条剪贴板文本；空串视为删除，返回是否有变更。
pub fn update_clip_entry(user_dir: Option<&Path>, index: usize, text: &str) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    let mut history = ClipboardHistory::open(dir);
    history.update_text(index, text).unwrap_or(false)
}

/// 删除第 `index` 条剪贴板记录。
pub fn remove_clip_entry(user_dir: Option<&Path>, index: usize) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    let mut history = ClipboardHistory::open(dir);
    history.remove(index).is_ok()
}

/// 清空全部剪贴板记录。
pub fn clear_clip_entries(user_dir: Option<&Path>) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    let mut history = ClipboardHistory::open(dir);
    history.clear().is_ok()
}

/// 把一段剪贴板文本存入指定分组常用语（空分组名回退默认分组）。
pub fn save_clip_as_phrase(user_dir: Option<&Path>, text: &str, group: &str) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    if text.trim().is_empty() {
        return false;
    }
    let target = if group.trim().is_empty() {
        DEFAULT_GROUP
    } else {
        group
    };
    let mut book = PhraseBook::open(dir);
    book.add(text, target, "").is_ok()
}

/// 新增或更新常用语（`index = None` 新增，`Some(i)` 更新第 `i` 条）；返回是否写入成功。
pub fn save_phrase_entry(
    user_dir: Option<&Path>,
    index: Option<usize>,
    text: &str,
    group: &str,
    code: &str,
) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    if text.trim().is_empty() {
        return false;
    }
    let target = if group.trim().is_empty() {
        DEFAULT_GROUP
    } else {
        group.trim()
    };
    let mut book = PhraseBook::open(dir);
    match index {
        Some(idx) => book.update(idx, text, target, code.trim()).unwrap_or(false),
        None => book.add(text, target, code.trim()).unwrap_or(false),
    }
}

/// 导出常用语编辑器预填 JSON（含现有分组列表；编辑已有项时带回 `text`/`group`/`code`）。
pub fn phrase_editor_json(user_dir: Option<&Path>, index: Option<usize>) -> String {
    let Some(dir) = user_dir else {
        return serde_json::json!({
            "text": "",
            "group": DEFAULT_GROUP,
            "code": "",
            "groups": [DEFAULT_GROUP],
        })
        .to_string();
    };
    let book = PhraseBook::open(dir);
    let mut groups = book.groups();
    if !groups.iter().any(|g| g == DEFAULT_GROUP) {
        groups.insert(0, DEFAULT_GROUP.to_owned());
    }
    let (text, group, code) = index
        .and_then(|i| book.phrases().get(i))
        .map(|p| (p.text.as_str(), p.group.as_str(), p.code.as_str()))
        .unwrap_or(("", DEFAULT_GROUP, ""));
    serde_json::json!({
        "text": text,
        "group": group,
        "code": code,
        "groups": groups,
    })
    .to_string()
}

/// 把常用语移到最前。
pub fn move_phrase_to_top(user_dir: Option<&Path>, global_index: usize) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    let mut book = PhraseBook::open(dir);
    book.move_to_top(global_index).is_ok()
}

/// 删除一条常用语。
pub fn remove_phrase_entry(user_dir: Option<&Path>, global_index: usize) -> bool {
    let Some(dir) = user_dir else {
        return false;
    };
    let mut book = PhraseBook::open(dir);
    book.remove(global_index).is_ok()
}

/// 删除红底色（左滑删除露出底色）。
pub(in crate::panel) const DELETE_RED: Color = Color::rgba(0xE0, 0x45, 0x45, 0xFF);
