//! 定制工具栏面板里一格右上角的角标。

#[derive(Clone, Copy)]
pub(in crate::panel) enum ToolBadge {
    Remove,
    Add,
    Placed,
}
