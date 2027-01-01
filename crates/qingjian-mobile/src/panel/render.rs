//! 覆盖面板的统一几何排版、命中测试与自绘渲染：
//! 候选展开网格、键盘布局选择器、符号/表情分类面板、编辑板，以及候选条工具栏与展开按钮。

use super::voice::{draw_voice_panel, hit_voice_panel};
use super::{
    ActivePanel, QuickToggles, ToolbarAction, ToolbarTool, expand_button_rect, toolbar_buttons_for,
    toolbar_card_rect, toolbar_middle_range,
};
use crate::layout::{KeyboardLayout, KeyboardMode};
use crate::overlays::ImageCache;
use crate::panel::catalog::draw::draw_catalog_panel;
use crate::panel::catalog::geometry::catalog_geometry;
use crate::panel::catalog::hit::hit_catalog_panel;
use crate::panel::catalog::layout::catalog_columns;
use crate::panel::catalog::layout::catalog_row_height;
use crate::panel::chrome::panel_card_rect;
use crate::panel::clipboard::data::ClipboardData;
use crate::panel::clipboard::draw::clipboard_list_rect;
use crate::panel::clipboard::draw::clipboard_panel_max_scroll;
use crate::panel::clipboard::draw::draw_clipboard_panel;
use crate::panel::clipboard::hit::hit_clipboard_panel;
use crate::panel::edit::draw_edit_panel;
use crate::panel::edit::hit_edit_panel;
use crate::panel::functions::draw_functions_panel;
use crate::panel::functions::hit_functions_panel;
use crate::panel::grid::CANDIDATE_SIDE_PT;
use crate::panel::grid::draw_candidate_grid;
use crate::panel::grid::hit_candidate_grid;
use crate::panel::grid::layout_candidate_cells;
use crate::panel::hit::PanelHit;
use crate::panel::pager::pager_height;
use crate::panel::picker::draw_layout_picker;
use crate::panel::picker::hit_layout_picker;
use crate::panel::pieces::draw_pieces_panel;
use crate::panel::pieces::hit_pieces_panel;
use crate::panel::pieces::pieces_area_rect;
use crate::panel::pieces::pieces_panel_max_scroll;
use crate::panel::toolbar::editor::draw_toolbar_panel;
use crate::panel::toolbar::editor::hit_toolbar_panel;
use crate::panel::toolbar::editor::toolbar_panel_max_scroll;
use crate::session::{CandidateBatch, DisplayCandidate, InputLanguage};
use crate::surface::icons::{PanelIcon, draw_brand_logo, draw_panel_icon};
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, TextPainter};

/// 在非组句态候选条内绘制工具栏（浮起圆角卡片 + 左品牌标 + 竖线 + 中间 5 格矢量图标 + 竖线 + 右收起图标）。
pub fn draw_idle_toolbar(
    canvas: &mut Canvas,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    tools: &[ToolbarTool],
    traditional: bool,
    scroll_px: f32,
    tools_replaced: bool,
) {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let strip_top = layout.strip_top_px();
    let strip_h = layout.strip_height_px;
    let cy = strip_top + strip_h * 0.5;

    // 铺与键盘一致的底板色，使工具栏卡片浮起并产生层次
    canvas.fill_rect(0.0, strip_top, w, strip_h, palette.board);

    let (cx0, cy0, cw, ch) = toolbar_card_rect(layout);
    let radius = palette.panel_radius_pt * scale;
    canvas.fill_round_rect(cx0, cy0 + scale, cw, ch, radius, palette.shadow);
    canvas.fill_round_rect(cx0, cy0, cw, ch, radius, palette.key);

    let (buttons, _) = toolbar_buttons_for(layout, tools, traditional, scroll_px);
    let (mid_left, mid_right) = toolbar_middle_range(layout);

    // 左端青简品牌标（30dp，居中于 logoSlot）
    draw_brand_logo(canvas, mid_left * 0.5, cy, 30.0 * scale);

    // 中间可横滑工具图标（26dp，严格裁切在两道竖线之间；展示系统自动填充 / 验证码浮条时让位）
    if !tools_replaced {
        canvas.push_clip(
            mid_left,
            strip_top,
            (mid_right - mid_left).max(1.0),
            strip_h,
            0.0,
        );
        for btn in &buttons {
            if !matches!(
                btn.action,
                ToolbarAction::Functions | ToolbarAction::HideKeyboard
            ) {
                if btn.x + btn.width < mid_left || btn.x > mid_right {
                    continue;
                }
                if let Some(icon) = btn.icon {
                    let color = if btn.active {
                        palette.brand
                    } else {
                        palette.gloss
                    };
                    draw_panel_icon(
                        canvas,
                        icon,
                        btn.x + btn.width * 0.5,
                        cy,
                        26.0 * scale,
                        color,
                    );
                }
            }
        }
        canvas.pop_clip();
    }

    // 两道 1dp × 24dp 竖分隔线
    let line_w = scale.max(1.0);
    let line_h = 24.0 * scale;
    let line_y = cy - line_h * 0.5;
    canvas.fill_rect(mid_left, line_y, line_w, line_h, palette.faint);
    canvas.fill_rect(mid_right, line_y, line_w, line_h, palette.faint);

    // 右端收起键盘图标（24dp）
    draw_panel_icon(
        canvas,
        PanelIcon::Hide,
        mid_right + (w - mid_right) * 0.5,
        cy,
        24.0 * scale,
        palette.gloss,
    );
}

/// 候选条右端的按钮：组句时是「展开候选」（⌄），
/// 联想、补全、联系人号码、撤销这些不在组句时出的候选是「关闭候选」（✕）。
pub fn draw_expand_button(
    canvas: &mut Canvas,
    _painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    candidates_top_px: f32,
    composing: bool,
) {
    let (x, y, w, h) = expand_button_rect(layout);
    let scale = layout.scale;
    let div_w = (0.7 * scale).max(1.0);
    canvas.fill_rect(x, y, w, (h - div_w).max(1.0), palette.strip_bg);
    let cy = (candidates_top_px + y + h) * 0.5;
    let line_h = 24.0 * scale;
    canvas.fill_rect(x, cy - line_h * 0.5, div_w, line_h, palette.faint);
    let icon = if composing {
        PanelIcon::Expand
    } else {
        PanelIcon::Close
    };
    draw_panel_icon(canvas, icon, x + w * 0.5, cy, 24.0 * scale, palette.text);
}

/// 绘制覆盖面板（候选展开网格 / 布局选择 / 符号与表情 / 编辑板 / 功能面板 / 定制工具栏 / 剪贴板 / 拆词 / 语音），并返回最新可滚动上限。
#[allow(clippy::too_many_arguments)]
pub fn draw_active_panel(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    image_cache: &mut ImageCache,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    panel: &ActivePanel,
    preedit: &str,
    preedit_pinned: (usize, usize),
    candidates: &[DisplayCandidate],
    single_chars: bool,
    candidate_batch: Option<CandidateBatch>,
    current_mode: KeyboardMode,
    language: InputLanguage,
    catalog_items: &[String],
    traditional: bool,
    toggles: QuickToggles,
    clipboard: &ClipboardData,
    has_selection: bool,
    clipboard_limit: usize,
    code_highlight: bool,
    text_scale: f32,
) -> f32 {
    let w = layout.width_px as f32;
    let top = layout.strip_top_px();
    let h = layout.height_px as f32;
    canvas.fill_rect(0.0, top, w, (h - top).max(0.0), palette.board);

    match panel {
        ActivePanel::None => 0.0,
        ActivePanel::CandidateGrid { scroll_y, .. } => draw_candidate_grid(
            canvas,
            painter,
            layout,
            palette,
            preedit,
            preedit_pinned,
            candidates,
            single_chars,
            candidate_batch,
            *scroll_y,
            text_scale,
        ),
        ActivePanel::LayoutPicker => {
            draw_layout_picker(canvas, painter, layout, palette, current_mode, language);
            0.0
        }
        ActivePanel::Catalog {
            kind,
            category_idx,
            scroll_y,
            locked,
            tab_scroll,
            swipe_dx,
            pressed_cell,
            ..
        } => draw_catalog_panel(
            canvas,
            painter,
            layout,
            palette,
            *kind,
            *category_idx,
            *locked,
            *tab_scroll,
            *swipe_dx,
            pressed_cell.as_ref().map(|(s, r)| (s.as_str(), *r)),
            catalog_items,
            *scroll_y,
        ),
        ActivePanel::Edit { selecting, pressed } => {
            draw_edit_panel(
                canvas,
                painter,
                layout,
                palette,
                *selecting,
                *pressed,
                has_selection,
            );
            0.0
        }
        ActivePanel::Functions { tab } => {
            draw_functions_panel(canvas, painter, layout, palette, *tab, traditional, toggles);
            0.0
        }
        ActivePanel::Toolbar {
            placed, scroll_y, ..
        } => draw_toolbar_panel(canvas, painter, layout, palette, placed, *scroll_y),
        ActivePanel::Clipboard {
            tab,
            group_idx,
            group_scroll_px,
            expanded,
            clear_armed,
            scroll_y,
            swipe_index,
            swipe_offset_px,
            ..
        } => draw_clipboard_panel(
            canvas,
            painter,
            image_cache,
            layout,
            palette,
            clipboard,
            *tab,
            *group_idx,
            *group_scroll_px,
            *expanded,
            *clear_armed,
            *scroll_y,
            *swipe_index,
            *swipe_offset_px,
            clipboard_limit,
            code_highlight,
        ),
        ActivePanel::Pieces {
            pieces,
            selected,
            scroll_y,
            ..
        } => draw_pieces_panel(
            canvas, painter, layout, palette, pieces, selected, *scroll_y,
        ),
        ActivePanel::Voice {
            holding,
            preparing,
            recognizing,
            target,
            action_label,
            levels,
        } => {
            draw_voice_panel(
                canvas,
                painter,
                layout,
                palette,
                *holding,
                *preparing,
                *recognizing,
                *target,
                action_label,
                levels,
            );
            0.0
        }
    }
}

/// 判断点 `(px, py)` 是否位于当前面板的可垂直滚动主体区域内。
pub fn panel_body_contains(layout: &KeyboardLayout, panel: &ActivePanel, px: f32, py: f32) -> bool {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let top = layout.strip_bottom_px();
    match panel {
        ActivePanel::CandidateGrid { .. } => {
            let side_w = CANDIDATE_SIDE_PT * scale;
            px >= 0.0 && px < (w - side_w) && py >= top && py <= h
        }
        ActivePanel::Catalog { kind, .. } => catalog_geometry(layout, *kind).grid.contains(px, py),
        ActivePanel::Toolbar { .. } => panel_card_rect(layout).contains(px, py),
        ActivePanel::Clipboard { tab, .. } => {
            clipboard_list_rect(layout, *tab == 1).contains(px, py)
        }
        ActivePanel::Pieces { .. } => pieces_area_rect(layout).contains(px, py),
        ActivePanel::LayoutPicker
        | ActivePanel::Edit { .. }
        | ActivePanel::Functions { .. }
        | ActivePanel::Voice { .. }
        | ActivePanel::None => false,
    }
}

/// 计算当前面板主体区域的最大可滚动偏移（像素）。
#[allow(clippy::too_many_arguments)]
pub fn compute_panel_max_scroll(
    layout: &KeyboardLayout,
    panel: &ActivePanel,
    candidates: &[DisplayCandidate],
    candidate_batch: Option<CandidateBatch>,
    catalog_items: &[String],
    clipboard: &ClipboardData,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    text_scale: f32,
) -> f32 {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let top = layout.strip_bottom_px();
    let body_h = (h - top).max(1.0);
    match panel {
        ActivePanel::CandidateGrid { .. } => {
            let side_w = CANDIDATE_SIDE_PT * scale;
            let body_w = (w - side_w).max(1.0);
            let (_, cells_h) =
                layout_candidate_cells(candidates, body_w, scale, text_scale, painter, palette);
            let total_h = cells_h + pager_height(candidate_batch, scale);
            (total_h - body_h).max(0.0)
        }
        ActivePanel::Catalog {
            kind, category_idx, ..
        } => {
            let geom = catalog_geometry(layout, *kind);
            let cols = catalog_columns(*kind, *category_idx, catalog_items, geom.grid.w, scale);
            let rows = catalog_items.len().div_ceil(cols);
            let row_h = catalog_row_height(*kind, cols, geom.grid, scale);
            (rows as f32 * row_h - geom.grid.h).max(0.0)
        }
        ActivePanel::Toolbar { placed, .. } => toolbar_panel_max_scroll(layout, placed.len()),
        ActivePanel::Clipboard {
            tab,
            group_idx,
            expanded,
            ..
        } => clipboard_panel_max_scroll(layout, clipboard, *tab, *group_idx, *expanded),
        ActivePanel::Pieces { pieces, .. } => {
            pieces_panel_max_scroll(layout, pieces, painter, palette)
        }
        ActivePanel::LayoutPicker
        | ActivePanel::Edit { .. }
        | ActivePanel::Functions { .. }
        | ActivePanel::Voice { .. }
        | ActivePanel::None => 0.0,
    }
}

/// 面板点击命中测试（与 `draw_active_panel` 共享几何算法）。
#[allow(clippy::too_many_arguments)]
pub fn hit_test_panel(
    layout: &KeyboardLayout,
    panel: &ActivePanel,
    candidates: &[DisplayCandidate],
    candidate_batch: Option<CandidateBatch>,
    catalog_items: &[String],
    clipboard: &ClipboardData,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    has_selection: bool,
    show_game_keyboard: bool,
    text_scale: f32,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    match panel {
        ActivePanel::None => None,
        ActivePanel::CandidateGrid { scroll_y, .. } => hit_candidate_grid(
            layout,
            candidates,
            candidate_batch,
            painter,
            palette,
            *scroll_y,
            text_scale,
            px,
            py,
        ),
        ActivePanel::LayoutPicker => hit_layout_picker(layout, px, py),
        ActivePanel::Catalog {
            kind,
            category_idx,
            scroll_y,
            tab_scroll,
            ..
        } => hit_catalog_panel(
            layout,
            *kind,
            *category_idx,
            catalog_items,
            *scroll_y,
            *tab_scroll,
            painter,
            palette,
            px,
            py,
        ),
        ActivePanel::Edit { selecting, .. } => {
            hit_edit_panel(layout, *selecting, has_selection, px, py)
        }
        ActivePanel::Functions { tab } => {
            hit_functions_panel(layout, *tab, show_game_keyboard, px, py)
        }
        ActivePanel::Toolbar {
            placed, scroll_y, ..
        } => hit_toolbar_panel(layout, placed, *scroll_y, px, py),
        ActivePanel::Clipboard {
            tab,
            group_idx,
            group_scroll_px,
            expanded,
            scroll_y,
            ..
        } => hit_clipboard_panel(
            layout,
            clipboard,
            *tab,
            *group_idx,
            *group_scroll_px,
            *expanded,
            *scroll_y,
            painter,
            palette,
            px,
            py,
        ),
        ActivePanel::Pieces {
            pieces, scroll_y, ..
        } => hit_pieces_panel(layout, pieces, *scroll_y, painter, palette, px, py),
        ActivePanel::Voice {
            holding,
            recognizing,
            ..
        } => hit_voice_panel(layout, *holding, *recognizing, px, py),
    }
}
