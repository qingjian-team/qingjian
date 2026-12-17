//! 删整行这一下要删多少、撤销时放回什么。

/// 删整行计划：还要从输入框再删的后缀，以及要记进「撤销」的整行文字（含按下删掉的那一字）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineDeletePlan {
    /// 还要从输入框光标前删除的后缀（UTF-8 切片，Android 取 UTF-16 长度、iOS 取 Character 数）。
    pub to_delete: String,

    /// 需要记进「撤销」的完整整行文字。
    pub removed: String,

    /// 删完后光标前仍保留的前缀（用于锚定「撤销」）。
    pub remaining_after: String,
}
