//! 键帽视觉风格分类：普通键、功能键、品牌强调键。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyStyle {
    /// 普通白/灰键（字母、数字、空格、标点）。
    Normal,

    /// 功能键（Shift、退格、切换、地球、中英）。
    Function,

    /// 品牌强调键（回车/确认）。
    Brand,
}
