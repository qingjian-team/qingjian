//! 分体键盘端到端单元测试：布局几何、滑行解码、工具栏、功能面板与渲染缓存。

mod layout;
mod panel;

use std::collections::HashSet;

use crate::overlays::OverlayState;
use crate::panel::{ActivePanel, ClipboardData, QuickToggles, ToolbarTool};
use crate::surface::SurfaceFrame;
use crate::top_bar::TopBar;
use crate::{
    DirtyRect, InputLanguage, KeyAction, KeySlot, KeyboardLayout, KeyboardMode, KeyboardSurface,
    LayoutSpec, MobilePalette, ShiftState, SplitConfig, SplitMode, SurfaceMetrics,
};

pub(super) fn split_auto_config() -> SplitConfig {
    SplitConfig {
        mode: SplitMode::Auto,
        ..SplitConfig::default()
    }
}

pub(super) fn split_auto_spec() -> LayoutSpec {
    LayoutSpec {
        split: split_auto_config(),
        ..LayoutSpec::default()
    }
}

pub(super) fn wide_metrics() -> SurfaceMetrics {
    SurfaceMetrics {
        width_pt: 800.0,
        height_pt: 300.0,
        scale: 2.0,
        needs_globe_key: false,
        ..SurfaceMetrics::default()
    }
}

pub(super) fn narrow_metrics() -> SurfaceMetrics {
    SurfaceMetrics {
        width_pt: 390.0,
        height_pt: 268.0,
        scale: 3.0,
        needs_globe_key: false,
        ..SurfaceMetrics::default()
    }
}

pub(super) fn letter_slots(layout: &KeyboardLayout, target: char) -> Vec<&KeySlot> {
    layout
        .keys
        .iter()
        .filter(|slot| matches!(slot.action, KeyAction::Letter { ch, .. } if ch == target))
        .collect()
}

pub(super) fn assert_layout_invariants(layout: &KeyboardLayout) {
    assert!(!layout.keys.is_empty());
    for (idx, slot) in layout.keys.iter().enumerate() {
        assert_eq!(slot.id, idx, "键槽 id 必须与下标一致");
        assert!(slot.width > 0.0, "键宽必须为正: {:?}", slot.label);
        assert!(slot.height > 0.0, "键高必须为正: {:?}", slot.label);
        assert!(
            slot.x >= 0.0 && slot.x + slot.width <= layout.width_px as f32 + 0.5,
            "键 {:?} 越出水平画布边界: x={}, w={}, surface_w={}",
            slot.label,
            slot.x,
            slot.width,
            layout.width_px
        );
    }
}

/// 渲染一帧无组句静态画面并返回脏矩形，供底图 / 候选条 / 面板缓存失效单测复用。
pub(super) fn render_static(
    surface: &mut KeyboardSurface,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    panel: &ActivePanel,
    toolbar_tools: &[ToolbarTool],
    key_text_scale: f32,
) -> DirtyRect {
    let pressed = HashSet::new();
    let overlays = OverlayState::default();
    let top_bar = TopBar::None;
    let clipboard_data = ClipboardData::default();
    let frame = SurfaceFrame {
        layout,
        palette,
        composing: false,
        preedit: "",
        preedit_cursor: 0,
        preedit_pinned: (0, 0),
        candidates: &[],
        candidate_scroll_px: 0.0,
        highlighted_candidate: None,
        side_slots: &[],
        side_scroll_px: 0.0,
        pressed_keys: &pressed,
        active_popups: &[],
        swipe_trail: &[],
        shift: ShiftState::Off,
        traditional: false,
        resizing: false,
        return_label: "",
        shuangpin_key: "xiaohe",
        shuangpin_hints: true,
        panel,
        all_candidates: &[],
        single_chars: false,
        candidate_batch: None,
        primary_mode: KeyboardMode::Qwerty,
        language: InputLanguage::Chinese,
        partner: InputLanguage::English,
        catalog_items: &[],
        quick_toggles: QuickToggles::default(),
        clipboard_data: &clipboard_data,
        has_selection: false,
        clipboard_limit: 100,
        code_highlight: false,
        toolbar_scroll_px: 0.0,
        toolbar_tools,
        tools_replaced: false,
        choice_popup: None,
        text_scale: 1.0,
        key_text_scale,
        top_bar: &top_bar,
        overlays: &overlays,
    };
    surface.render(&frame).expect("render static frame")
}
