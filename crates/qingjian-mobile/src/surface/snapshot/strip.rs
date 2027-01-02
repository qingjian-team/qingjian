//! 候选条快照。

use crate::panel::ToolbarTool;

/// 候选条增量比对快照：任一字段变化时把候选条标脏。
#[derive(Debug, Clone, PartialEq)]
pub(in crate::surface) struct StripSnapshot {
    pub(in crate::surface) composing: bool,
    pub(in crate::surface) preedit: String,
    pub(in crate::surface) preedit_cursor: usize,
    pub(in crate::surface) preedit_pinned: (usize, usize),
    pub(in crate::surface) scroll_px_tenths: i32,
    pub(in crate::surface) highlighted: Option<usize>,
    pub(in crate::surface) traditional: bool,
    pub(in crate::surface) resizing: bool,
    pub(in crate::surface) height_percent: u16,
    pub(in crate::surface) toolbar_scroll_tenths: i32,
    pub(in crate::surface) toolbar_tools: Vec<ToolbarTool>,
    pub(in crate::surface) tools_replaced: bool,
    pub(in crate::surface) text_scale_pct: u16,
    pub(in crate::surface) candidates: Vec<(String, String, bool, bool, bool, bool)>,

    pub(in crate::surface) split_active: bool,
}
