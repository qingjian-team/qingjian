//! 划键方向（字母/数字键只认 `Up`，删除键同时支持 `Up` 清空、`Down` 删整行、`Left` 删一词）。

/// 划键方向（字母/数字键只认 `Up`，删除键同时支持 `Up` 清空、`Down` 删整行、`Left` 删一词）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlickDir {
    #[default]
    None,
    Up,
    Down,
    Left,
}
