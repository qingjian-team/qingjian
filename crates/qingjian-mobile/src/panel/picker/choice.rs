//! 键盘选择面板里的一格。

use crate::panel::picker::target::PickerTarget;

#[derive(Clone, Copy)]
pub(in crate::panel) struct PickerChoice {
    pub(in crate::panel) target: PickerTarget,
    pub(in crate::panel) glyph: &'static str,
    pub(in crate::panel) keys: &'static str,
    pub(in crate::panel) label: &'static str,
}
