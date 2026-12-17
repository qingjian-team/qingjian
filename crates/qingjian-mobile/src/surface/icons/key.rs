//! 主键盘功能键图标（24×24 坐标系，线宽 1.8）。

/// 主键盘功能键图标（24×24 坐标系，线宽 1.8）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyIcon {
    /// Shift 箭头（`filled = true` 时实心填充 + 描边，对应单次大写或锁定大写）。
    Shift { filled: bool },
    /// 退格删除图标。
    Backspace,
    /// 回车换行图标（当输入框未声明自定义动作文案时绘制）。
    Enter,
}
