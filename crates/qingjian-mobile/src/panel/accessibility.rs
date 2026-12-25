//! 覆盖面板导出给 TalkBack / VoiceOver 的无障碍节点。

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::{KeyboardLayout, KeyboardMode};
use crate::panel::catalog::geometry::catalog_geometry;
use crate::panel::catalog::layout::catalog_category_rects;
use crate::panel::catalog::layout::catalog_side_rects;
use crate::panel::catalog::layout::kaomoji_category_index;
use crate::panel::catalog::layout::visible_catalog_categories;
use crate::panel::chrome::{header_left_rect, header_right_icon_rect, header_tab_rects};
use crate::panel::clipboard::accessibility::clipboard_accessibility_nodes;
use crate::panel::clipboard::data::ClipboardData;
use crate::panel::edit::edit_panel_geometry;
use crate::panel::functions::functions_accessibility_nodes;
use crate::panel::grid::CANDIDATE_SIDE_PT;
use crate::panel::grid::candidate_header_rects;
use crate::panel::grid::candidate_side_rects;
use crate::panel::grid::layout_candidate_cells;
use crate::panel::pager::pager_buttons;
use crate::panel::picker::PICKER_CHOICES;
use crate::panel::picker::is_picker_selected;
use crate::panel::picker::layout_picker_cell_rects;
use crate::panel::pieces::pieces_accessibility_nodes;
use crate::panel::rect::PanelRect;
use crate::panel::toolbar::editor::toolbar_panel_accessibility_nodes;
use crate::panel::voice::voice_accessibility_nodes;
use crate::panel::{ActivePanel, CatalogKind, QuickToggles};
use crate::session::{CandidateBatch, DisplayCandidate, InputLanguage};
use crate::theme::MobilePalette;
use bamboo_slip::TextPainter;

/// 导出当前打开的覆盖面板的无障碍节点列表（供 TalkBack / VoiceOver 桥接）。
#[allow(clippy::too_many_arguments)]
pub fn panel_accessibility_nodes(
    layout: &KeyboardLayout,
    panel: &ActivePanel,
    candidates: &[DisplayCandidate],
    clipboard_data: &ClipboardData,
    current_mode: KeyboardMode,
    language: InputLanguage,
    single_chars: bool,
    candidate_batch: Option<CandidateBatch>,
    traditional: bool,
    toggles: QuickToggles,
    text_scale: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> Vec<AccessibilityNode> {
    let mut nodes = Vec::new();
    let mut next_id = 1000_u32;
    let mut push = |label: &str, role: AccessibilityRole, rect: PanelRect, active: bool| {
        nodes.push(AccessibilityNode {
            id: next_id,
            label: label.to_owned(),
            role,
            x: rect.x,
            y: rect.y,
            width: rect.w,
            height: rect.h,
            active,
        });
        next_id += 1;
    };

    match panel {
        ActivePanel::None => {}
        ActivePanel::LayoutPicker => {
            push(
                "返回",
                AccessibilityRole::Button,
                header_left_rect(layout),
                false,
            );
            push(
                "设置",
                AccessibilityRole::Button,
                header_right_icon_rect(layout),
                false,
            );
            for (idx, rect) in layout_picker_cell_rects(layout).into_iter().enumerate() {
                let choice = PICKER_CHOICES[idx];
                let selected = is_picker_selected(choice.target, current_mode, language);
                push(choice.label, AccessibilityRole::Button, rect, selected);
            }
        }
        ActivePanel::CandidateGrid { scroll_y, .. } => {
            let [all_rect, single_rect, collapse_rect] = candidate_header_rects(layout);
            push("全部", AccessibilityRole::Button, all_rect, !single_chars);
            push("单字", AccessibilityRole::Button, single_rect, single_chars);
            push("收起候选", AccessibilityRole::Button, collapse_rect, false);
            let side = candidate_side_rects(layout);
            for (label, rect) in ["返回", "删除", "重输"].into_iter().zip(side) {
                push(label, AccessibilityRole::Button, rect, false);
            }
            let header_bottom = layout.strip_bottom_px();
            let side_w = CANDIDATE_SIDE_PT * layout.scale;
            let body_x = if layout.thumb_side == crate::layout::ThumbSide::Left {
                side_w
            } else {
                0.0
            };
            let body_w = (layout.width_px as f32 - side_w).max(1.0);
            let body_bottom = layout.height_px as f32;
            let (cells, cells_h) = layout_candidate_cells(
                candidates,
                body_w,
                layout.scale,
                text_scale,
                painter,
                palette,
            );
            let is_first_batch = candidate_batch.is_none_or(|batch| !batch.has_previous());
            for (idx, (cand, rect)) in candidates.iter().zip(cells).enumerate() {
                let top = header_bottom + rect.y - *scroll_y;
                let bottom = top + rect.h;
                if bottom <= header_bottom || top >= body_bottom {
                    continue;
                }
                let vis_top = top.max(header_bottom);
                let vis_bottom = bottom.min(body_bottom);
                if vis_bottom <= vis_top {
                    continue;
                }
                let label = if cand.gloss.is_empty() {
                    cand.word.clone()
                } else {
                    format!("{} {}", cand.word, cand.gloss)
                };
                push(
                    &label,
                    AccessibilityRole::Candidate,
                    PanelRect {
                        x: body_x + rect.x,
                        y: vis_top,
                        w: rect.w,
                        h: vis_bottom - vis_top,
                    },
                    is_first_batch && idx == 0,
                );
            }
            if let Some(batch) = candidate_batch {
                for (label, _, rect) in pager_buttons(batch, body_w, cells_h, layout.scale) {
                    let top = header_bottom + rect.y - *scroll_y;
                    let vis_top = top.max(header_bottom);
                    let vis_bottom = (top + rect.h).min(body_bottom);
                    if vis_bottom <= vis_top {
                        continue;
                    }
                    push(
                        label,
                        AccessibilityRole::Button,
                        PanelRect {
                            x: body_x + rect.x,
                            y: vis_top,
                            w: rect.w,
                            h: vis_bottom - vis_top,
                        },
                        false,
                    );
                }
            }
        }
        ActivePanel::Catalog {
            kind,
            category_idx,
            locked,
            tab_scroll,
            ..
        } => {
            let geom = catalog_geometry(layout, *kind);
            if *kind == CatalogKind::Emoji {
                push(
                    "返回",
                    AccessibilityRole::Button,
                    header_left_rect(layout),
                    false,
                );
                let top_tabs = header_tab_rects(layout, 2, false);
                let kaomoji_idx = kaomoji_category_index();
                let on_kaomoji = kaomoji_idx == Some(*category_idx);
                push("Emoji", AccessibilityRole::Button, top_tabs[0], !on_kaomoji);
                push("颜文字", AccessibilityRole::Button, top_tabs[1], on_kaomoji);
                push("删除", AccessibilityRole::Button, geom.bottom_key, false);
            } else {
                if let Some(back) = geom.column_back {
                    push("返回", AccessibilityRole::Button, back, false);
                } else {
                    push(
                        "返回键盘",
                        AccessibilityRole::Button,
                        geom.bottom_key,
                        false,
                    );
                }
                let side_slots = catalog_side_rects(geom.side, geom.side_column);
                if geom.side_column {
                    push("删除", AccessibilityRole::Button, side_slots[0], false);
                    push("锁定", AccessibilityRole::Button, side_slots[1], *locked);
                } else {
                    push("返回", AccessibilityRole::Button, side_slots[0], false);
                    push("删除", AccessibilityRole::Button, side_slots[1], false);
                    push("锁定", AccessibilityRole::Button, side_slots[2], *locked);
                }
            }
            let (cat_names, cat_indices) = visible_catalog_categories(*kind, *category_idx);
            let (rects, _) = catalog_category_rects(
                painter,
                &geom,
                &cat_names,
                *tab_scroll,
                layout.scale,
                palette,
            );
            for ((name, orig_idx), rect) in cat_names.into_iter().zip(cat_indices).zip(rects) {
                if rect.x + rect.w <= geom.bottom_tabs.x
                    || rect.x >= geom.bottom_tabs.x + geom.bottom_tabs.w
                    || rect.y + rect.h <= geom.bottom_tabs.y
                    || rect.y >= geom.bottom_tabs.y + geom.bottom_tabs.h
                {
                    continue;
                }
                push(
                    name,
                    AccessibilityRole::SideItem,
                    rect,
                    orig_idx == *category_idx,
                );
            }
        }
        ActivePanel::Edit { selecting, .. } => {
            push(
                "返回",
                AccessibilityRole::Button,
                header_left_rect(layout),
                false,
            );
            let geom = edit_panel_geometry(layout);
            push(
                if *selecting {
                    "取消选择"
                } else {
                    "开始选择"
                },
                AccessibilityRole::Button,
                geom.select,
                *selecting,
            );
            for (label, rect) in [
                (
                    "光标上移",
                    PanelRect {
                        x: geom.pad.x + geom.pad.w * 0.25,
                        y: geom.pad.y,
                        w: geom.pad.w * 0.5,
                        h: geom.pad.h * 0.38,
                    },
                ),
                (
                    "光标下移",
                    PanelRect {
                        x: geom.pad.x + geom.pad.w * 0.25,
                        y: geom.pad.y + geom.pad.h * 0.62,
                        w: geom.pad.w * 0.5,
                        h: geom.pad.h * 0.38,
                    },
                ),
                (
                    "光标左移",
                    PanelRect {
                        x: geom.pad.x,
                        y: geom.pad.y + geom.pad.h * 0.25,
                        w: geom.pad.w * 0.38,
                        h: geom.pad.h * 0.5,
                    },
                ),
                (
                    "光标右移",
                    PanelRect {
                        x: geom.pad.x + geom.pad.w * 0.62,
                        y: geom.pad.y + geom.pad.h * 0.25,
                        w: geom.pad.w * 0.38,
                        h: geom.pad.h * 0.5,
                    },
                ),
                ("删除", geom.delete),
                ("复制", geom.copy),
                ("剪切", geom.cut),
                ("移到行首", geom.start),
                ("全选", geom.select_all),
                ("移到行尾", geom.end),
                ("粘贴", geom.paste),
            ] {
                push(label, AccessibilityRole::Button, rect, false);
            }
        }
        ActivePanel::Functions { tab } => {
            return functions_accessibility_nodes(layout, *tab, traditional, toggles);
        }
        ActivePanel::Toolbar {
            placed, scroll_y, ..
        } => {
            return toolbar_panel_accessibility_nodes(layout, placed, *scroll_y);
        }
        ActivePanel::Clipboard {
            tab,
            group_idx,
            group_scroll_px,
            expanded,
            scroll_y,
            ..
        } => {
            return clipboard_accessibility_nodes(
                layout,
                clipboard_data,
                *tab,
                *group_idx,
                *group_scroll_px,
                *expanded,
                *scroll_y,
                painter,
                palette,
            );
        }
        ActivePanel::Pieces {
            pieces,
            selected,
            scroll_y,
            ..
        } => {
            return pieces_accessibility_nodes(
                layout, pieces, selected, *scroll_y, painter, palette,
            );
        }
        ActivePanel::Voice { action_label, .. } => {
            return voice_accessibility_nodes(layout, action_label);
        }
    }
    nodes
}
