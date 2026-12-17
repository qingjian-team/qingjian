//! 编辑板内可按压高亮的单个按键标识。

/// 编辑板内可按压高亮的单个按键标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditTile {
    Up,
    Down,
    Left,
    Right,
    Select,
    Delete,
    Copy,
    Cut,
    Start,
    SelectAll,
    End,
    Paste,
}
