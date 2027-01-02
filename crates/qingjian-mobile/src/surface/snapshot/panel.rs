//! 覆盖面板快照。

use crate::gesture::ChoicePopupSig;
use crate::layout::{KeyboardMode, ThumbSide};
use crate::overlays::OverlaySnapshot;
use crate::panel::{CatalogKind, EditTile, QuickToggles, ToolbarTool};
use crate::session::InputLanguage;
use crate::theme::MobilePalette;
use crate::top_bar::TopBarSnapshot;

/// 覆盖面板渲染快照：用于跳过无变化的面板重画，并在面板关闭时无损切回底图。
#[derive(Debug, Clone, PartialEq)]
pub(in crate::surface) struct PanelSnapshot {
    pub(in crate::surface) kind_tag: u8,
    pub(in crate::surface) catalog_kind: Option<CatalogKind>,
    pub(in crate::surface) category_idx: usize,
    pub(in crate::surface) scroll_px: i32,
    pub(in crate::surface) single_chars: bool,
    pub(in crate::surface) selecting: bool,
    pub(in crate::surface) has_selection: bool,
    pub(in crate::surface) traditional: bool,
    pub(in crate::surface) clipboard_limit: usize,
    pub(in crate::surface) code_highlight: bool,
    pub(in crate::surface) text_scale_pct: u16,
    pub(in crate::surface) choice_popup_sig: Option<ChoicePopupSig>,
    pub(in crate::surface) quick_toggles: QuickToggles,
    pub(in crate::surface) toolbar_placed: Vec<ToolbarTool>,
    pub(in crate::surface) clipboard_sig:
        (usize, usize, Option<usize>, bool, Option<usize>, i32, i32),
    pub(in crate::surface) catalog_overlay: (i32, Option<String>),
    pub(in crate::surface) edit_pressed: Option<EditTile>,
    pub(in crate::surface) pieces_sig: (usize, usize),
    pub(in crate::surface) voice_sig: (bool, bool, u8, u64),
    pub(in crate::surface) primary_mode: KeyboardMode,
    pub(in crate::surface) language: InputLanguage,
    pub(in crate::surface) thumb_side: ThumbSide,
    pub(in crate::surface) palette: MobilePalette,
    pub(in crate::surface) width_px: u32,
    pub(in crate::surface) height_px: u32,
    pub(in crate::surface) preedit: String,
    pub(in crate::surface) preedit_pinned: (usize, usize),
    pub(in crate::surface) candidate_count: usize,
    pub(in crate::surface) first_candidate: String,
    pub(in crate::surface) catalog_len: usize,
    pub(in crate::surface) first_clip_image: Option<String>,
    pub(in crate::surface) top_bar: TopBarSnapshot,
    pub(in crate::surface) overlays: OverlaySnapshot,

    pub(in crate::surface) split_active: bool,
}

impl PanelSnapshot {
    pub(in crate::surface) fn differs_only_by_scroll(&self, other: &Self) -> bool {
        if self.scroll_px == other.scroll_px {
            return false;
        }
        if self.catalog_overlay.1.is_some() || other.catalog_overlay.1.is_some() {
            return false;
        }
        let mut a = self.clone();
        let mut b = other.clone();
        a.scroll_px = 0;
        b.scroll_px = 0;
        a == b
    }
}
