//! 文本编辑板语义动作。

use crate::session::edit::direction::CursorDirection;

/// 文本编辑板语义动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditAction {
    /// 移动光标（`selecting == true` 时带着选区扩展）。
    Move {
        /// 移动方向。
        direction: CursorDirection,

        /// 是否处于选择态。
        selecting: bool,
    },

    /// 全选输入框内容。
    SelectAll,

    /// 复制选区。
    Copy,

    /// 剪切选区。
    Cut,

    /// 粘贴系统剪贴板内容。
    Paste,
}
