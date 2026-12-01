//! `frames.json` 里的一帧。

use super::window::Window;

/// 一帧：敲了什么、应用里显示什么、候选窗里画什么。
#[derive(serde::Serialize)]
pub struct Entry {
    /// 图的文件名；这一帧没在组句（整段上屏之后）时为空。
    pub file: String,

    /// 敲的键，或 `!N`。
    pub input: String,

    /// 光标前的文字（`--png-context`）。
    pub context: Option<String>,

    /// `!N` 这一步上屏的文字；分次选词只留在拼音行里、没上屏时为空。
    pub committed: Option<String>,

    /// 应用里的行内文字（marked text）。
    pub marked: String,

    /// 行内文字里光标的字符位置。
    pub cursor: usize,

    /// 候选窗里画的内容。
    pub window: Window,
}
