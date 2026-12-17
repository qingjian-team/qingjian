//! 构建布局时一个键的规格。

use crate::layout::{KeyAction, KeyStyle};

pub(in crate::layout) struct KeySpec {
    pub(in crate::layout) label: String,
    pub(in crate::layout) sub_label: Option<String>,
    pub(in crate::layout) top_hint: Option<String>,
    pub(in crate::layout) bottom_hint: Option<String>,
    pub(in crate::layout) weight: f32,
    pub(in crate::layout) style: KeyStyle,
    pub(in crate::layout) popup: bool,
    pub(in crate::layout) action: KeyAction,
}

impl KeySpec {
    pub(in crate::layout) fn simple(
        label: impl Into<String>,
        sub_label: Option<String>,
        weight: f32,
        style: KeyStyle,
        popup: bool,
        action: KeyAction,
    ) -> Self {
        Self {
            label: label.into(),
            sub_label,
            top_hint: None,
            bottom_hint: None,
            weight,
            style,
            popup,
            action,
        }
    }
}
