//! 键区底图缓存的键：布局、配色与开关都一样才复用。

use crate::gesture::ShiftState;
use crate::layout::{KeyboardMode, ThumbSide};
use crate::session::InputLanguage;
use crate::theme::MobilePalette;

/// 静态底图缓存键：只有这些影响底图静态键面的状态变化时才重建 `base_cache`。
#[derive(Debug, Clone, PartialEq)]
pub(in crate::surface) struct BaseCacheKey {
    pub(in crate::surface) width_px: u32,
    pub(in crate::surface) height_px: u32,
    pub(in crate::surface) top_bar_height_px: u32,
    pub(in crate::surface) mode: KeyboardMode,
    pub(in crate::surface) palette: MobilePalette,
    pub(in crate::surface) shift: ShiftState,
    pub(in crate::surface) shift_as_separator: bool,
    pub(in crate::surface) chinese_mode: bool,
    pub(in crate::surface) language: InputLanguage,
    pub(in crate::surface) partner: InputLanguage,
    pub(in crate::surface) thumb_side: ThumbSide,
    pub(in crate::surface) full_width_punct: bool,
    pub(in crate::surface) needs_globe_key: bool,
    pub(in crate::surface) return_label: String,
    pub(in crate::surface) shuangpin_key: String,
    pub(in crate::surface) shuangpin_hints: bool,
    pub(in crate::surface) key_text_scale_pct: u16,

    pub(in crate::surface) is_split: bool,

    pub(in crate::surface) split_duplicate_keys: bool,

    pub(in crate::surface) split_gap_percent: u16,
}
