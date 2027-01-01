//! 候选展开网格：按字宽排格子、顶栏页签、侧边操作列，绘制与命中。

use crate::layout::{KeyboardLayout, ThumbSide};
use crate::panel::chrome::{fitted_style, text_style};
use crate::panel::hit::PanelHit;
use crate::panel::pager::{draw_pager, pager_buttons, pager_height};
use crate::panel::rect::PanelRect;
use crate::session::{CandidateBatch, DisplayCandidate};
use crate::surface::icons::{KeyIcon, PanelIcon, draw_key_icon, draw_panel_icon};
use crate::theme::MobilePalette;
use bamboo_slip::{Canvas, FontWeight, TextPainter};

/// 候选展开网格操作列逻辑宽度（点）。
const CANDIDATE_SIDE_PT: f32 = 64.0;

/// 候选展开网格单行逻辑高度（点，与安卓 `CandidateGrid.ROW_DP = 58f` 同值）。
pub(in crate::panel) const CANDIDATE_ROW_PT: f32 = 58.0;

/// 候选展开网格单行最多容纳格子数（与安卓 `CandidateGrid.MAX_PER_ROW = 5` 同值）。
pub(in crate::panel) const CANDIDATE_MAX_PER_ROW: usize = 5;

/// 候选展开顶栏「收起」与「全部/单字」页签宽度（点）。
pub(in crate::panel) const CANDIDATE_COLLAPSE_PT: f32 = 56.0;

pub(in crate::panel) const CANDIDATE_TAB_PT: f32 = 56.0;

/// 绘制、点选与滚动共用的候选区域，排除顶栏和常用手一侧的操作列。
pub(in crate::panel) fn candidate_body_rect(layout: &KeyboardLayout) -> PanelRect {
    let side_w = CANDIDATE_SIDE_PT * layout.scale;
    let top = layout.strip_bottom_px();
    PanelRect {
        x: if layout.thumb_side == ThumbSide::Left {
            side_w
        } else {
            0.0
        },
        y: top,
        w: (layout.width_px as f32 - side_w).max(1.0),
        h: (layout.height_px as f32 - top).max(1.0),
    }
}

/// 操作列的按钮包含边界，分界线上的触摸也归按钮。
pub(in crate::panel) fn candidate_body_at(
    layout: &KeyboardLayout,
    px: f32,
    py: f32,
) -> Option<PanelRect> {
    let body = candidate_body_rect(layout);
    let inside = if layout.thumb_side == ThumbSide::Left {
        px > body.x && px < body.x + body.w
    } else {
        px >= body.x && px < body.x + body.w
    };
    (inside && py >= body.y && py <= body.y + body.h).then_some(body)
}

#[allow(clippy::too_many_arguments)]
pub(in crate::panel) fn draw_candidate_grid(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    preedit: &str,
    preedit_pinned: (usize, usize),
    candidates: &[DisplayCandidate],
    single_chars: bool,
    candidate_batch: Option<CandidateBatch>,
    scroll_y: f32,
    text_scale: f32,
) -> f32 {
    let scale = layout.scale;
    let ts = text_scale.clamp(0.75, 1.5);
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let header_top = layout.strip_top_px();
    let header_h = layout.strip_height_px;
    let left_side = layout.thumb_side == ThumbSide::Left;
    let PanelRect {
        x: body_x,
        y: header_bottom,
        w: body_w,
        h: body_h,
    } = candidate_body_rect(layout);
    let div_h = (0.7 * scale).max(1.0);

    // 顶栏（surface 底 + 拼音 + 全部/单字下划线页签 + 矢量 COLLAPSE + 底细线）
    canvas.fill_rect(0.0, header_top, w, header_h, palette.key);
    let [all_rect, single_rect, collapse_rect] = candidate_header_rects(layout);
    let cy = header_top + header_h * 0.5;
    let origin_x = if left_side {
        collapse_rect.x + collapse_rect.w + 8.0 * scale
    } else {
        16.0 * scale
    };
    let preedit_max = (all_rect.x - origin_x - 14.0 * scale).max(1.0);
    let preedit_style = fitted_style(
        painter,
        preedit,
        16.0,
        preedit_max,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );
    let psz = painter.measure(preedit, &preedit_style);
    let origin_y = cy - psz.height * 0.5;
    painter.draw(canvas, preedit, &preedit_style, origin_x, origin_y);
    let chars: Vec<char> = preedit.chars().collect();
    let pin_end = preedit_pinned.1.min(chars.len());
    let pin_start = preedit_pinned.0.min(pin_end);
    if pin_start < pin_end {
        let prefix_start: String = chars[..pin_start].iter().collect();
        let prefix_end: String = chars[..pin_end].iter().collect();
        let x0 = if pin_start == 0 {
            0.0
        } else {
            painter.measure(&prefix_start, &preedit_style).width
        };
        let x1 = painter.measure(&prefix_end, &preedit_style).width;
        let ul_h = (1.25 * scale).max(1.0);
        canvas.fill_rect(
            origin_x + x0,
            origin_y + psz.height - ul_h,
            (x1 - x0).max(1.0),
            ul_h,
            palette.gloss,
        );
    }

    for (label, rect, selected) in [
        ("全部", all_rect, !single_chars),
        ("单字", single_rect, single_chars),
    ] {
        let style = text_style(
            16.0,
            scale,
            FontWeight::REGULAR,
            if selected {
                palette.brand
            } else {
                palette.gloss
            },
            palette.text_gamma,
        );
        let sz = painter.measure(label, &style);
        let cx = rect.x + rect.w * 0.5;
        painter.draw(
            canvas,
            label,
            &style,
            cx - sz.width * 0.5,
            cy - sz.height * 0.5,
        );
        if selected {
            canvas.fill_rect(
                cx - 12.0 * scale,
                header_bottom - 6.0 * scale,
                24.0 * scale,
                (1.5 * scale).max(1.0),
                palette.brand,
            );
        }
    }

    draw_panel_icon(
        canvas,
        PanelIcon::Collapse,
        collapse_rect.x + collapse_rect.w * 0.5,
        cy,
        26.0 * scale,
        palette.text,
    );
    canvas.fill_rect(0.0, header_bottom - div_h, w, div_h, palette.faint);

    // 候选主体（按行自适应宽度撑满，字号/云图标/行高随 text_scale 缩放，细线分格）
    let (cells, cells_h) = layout_candidate_cells(candidates, body_w, scale, ts, painter, palette);
    let total_h = cells_h + pager_height(candidate_batch, scale);
    let is_first_batch = candidate_batch.is_none_or(|batch| !batch.has_previous());
    let cloud_pt = 16.0 * ts;
    let cloud_icon_px = cloud_pt * scale;
    let cloud_gap_px = 4.0 * scale;
    let contact_mark_px = 11.0 * scale;
    canvas.push_clip(body_x, header_bottom, body_w, body_h, 0.0);
    for (idx, rect) in cells.iter().enumerate() {
        let cell_x = body_x + rect.x;
        let y = header_bottom + rect.y - scroll_y;
        if y + rect.h < header_bottom || y > h {
            continue;
        }
        let cand = &candidates[idx];
        let max_w = (rect.w - 14.0 * scale).max(1.0);
        let word_color = if is_first_batch && idx == 0 {
            palette.brand
        } else if cand.cloud {
            palette.cloud
        } else {
            palette.text
        };
        let cloud_w = if cand.cloud {
            cloud_icon_px + cloud_gap_px
        } else {
            0.0
        };
        let wstyle = fitted_style(
            painter,
            &cand.word,
            19.0 * ts,
            (max_w - cloud_w).max(1.0),
            scale,
            FontWeight::REGULAR,
            word_color,
            palette.text_gamma,
        );
        let wsz = painter.measure(&cand.word, &wstyle);
        let cx = cell_x + rect.w * 0.5;
        let cell_cy = y + rect.h * 0.5;
        let word_cx = cx + cloud_w * 0.5;
        let word_y = if cand.gloss.is_empty() {
            cell_cy
        } else {
            cell_cy - 8.0 * ts * scale
        };
        painter.draw(
            canvas,
            &cand.word,
            &wstyle,
            word_cx - wsz.width * 0.5,
            word_y - wsz.height * 0.5,
        );
        if cand.cloud {
            draw_panel_icon(
                canvas,
                PanelIcon::Cloud,
                word_cx - wsz.width * 0.5 - cloud_w + cloud_icon_px * 0.5,
                word_y,
                cloud_icon_px,
                palette.cloud,
            );
        }
        if cand.contact {
            draw_panel_icon(
                canvas,
                PanelIcon::User,
                cell_x + rect.w - contact_mark_px * 0.75,
                y + contact_mark_px * 0.85,
                contact_mark_px,
                palette.gloss,
            );
        }
        if !cand.gloss.is_empty() {
            let gcolor = if cand.fresh {
                palette.fresh
            } else {
                palette.gloss
            };
            let gstyle = fitted_style(
                painter,
                &cand.gloss,
                11.0 * ts,
                max_w,
                scale,
                FontWeight::REGULAR,
                gcolor,
                palette.text_gamma,
            );
            let gsz = painter.measure(&cand.gloss, &gstyle);
            painter.draw(
                canvas,
                &cand.gloss,
                &gstyle,
                cx - gsz.width * 0.5,
                cell_cy + 13.0 * ts * scale - gsz.height * 0.5,
            );
        }
        if rect.x + rect.w < body_w - 1.0 {
            canvas.fill_rect(
                cell_x + rect.w - div_h,
                y + 14.0 * scale,
                div_h,
                (rect.h - 28.0 * scale).max(1.0),
                palette.faint,
            );
        }
        if rect.x <= 0.5 {
            canvas.fill_rect(body_x, y + rect.h - div_h, body_w, div_h, palette.faint);
        }
    }
    if let Some(batch) = candidate_batch {
        draw_pager(
            canvas,
            painter,
            palette,
            batch,
            body_x,
            header_bottom + cells_h - scroll_y,
            body_w,
            scale,
            ts,
        );
    }
    canvas.pop_clip();

    // 操作列：整块 functionalKey，平分 3 格（返回 / 矢量 Backspace / 重输），左手便捷时放左侧
    let side_btns = candidate_side_rects(layout);
    let side = side_btns[0];
    canvas.fill_rect(side.x, side.y, side.w, body_h, palette.function_key);
    let side_style = text_style(
        16.0,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );
    for (i, rect) in side_btns.iter().enumerate() {
        let cx = rect.x + rect.w * 0.5;
        let rcy = rect.y + rect.h * 0.5;
        match i {
            0 => {
                let sz = painter.measure("返回", &side_style);
                painter.draw(
                    canvas,
                    "返回",
                    &side_style,
                    cx - sz.width * 0.5,
                    rcy - sz.height * 0.5,
                );
            }
            1 => {
                draw_key_icon(
                    canvas,
                    KeyIcon::Backspace,
                    cx,
                    rcy,
                    24.0 * scale,
                    palette.text,
                );
            }
            _ => {
                let sz = painter.measure("重输", &side_style);
                painter.draw(
                    canvas,
                    "重输",
                    &side_style,
                    cx - sz.width * 0.5,
                    rcy - sz.height * 0.5,
                );
            }
        }
        if i > 0 {
            canvas.fill_rect(rect.x, rect.y, rect.w, div_h, palette.faint);
        }
    }

    (total_h - body_h).max(0.0)
}

#[allow(clippy::too_many_arguments)]
pub(in crate::panel) fn hit_candidate_grid(
    layout: &KeyboardLayout,
    candidates: &[DisplayCandidate],
    candidate_batch: Option<CandidateBatch>,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    scroll_y: f32,
    text_scale: f32,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    let [all_rect, single_rect, collapse_rect] = candidate_header_rects(layout);
    if collapse_rect.contains(px, py) {
        return Some(PanelHit::Close);
    }
    if all_rect.contains(px, py) {
        return Some(PanelHit::SetSingleChars(false));
    }
    if single_rect.contains(px, py) {
        return Some(PanelHit::SetSingleChars(true));
    }
    let side = candidate_side_rects(layout);
    if side[0].contains(px, py) {
        return Some(PanelHit::Close);
    }
    if side[1].contains(px, py) {
        return Some(PanelHit::Backspace);
    }
    if side[2].contains(px, py) {
        return Some(PanelHit::Clear);
    }
    let body = candidate_body_at(layout, px, py)?;
    let (cells, cells_h) = layout_candidate_cells(
        candidates,
        body.w,
        layout.scale,
        text_scale,
        painter,
        palette,
    );
    let content_x = px - body.x;
    let content_y = py - body.y + scroll_y;
    if let Some((idx, _)) = cells
        .iter()
        .enumerate()
        .find(|(_, r)| r.contains(content_x, content_y))
    {
        return Some(PanelHit::SelectCandidate(idx));
    }
    pager_buttons(candidate_batch?, body.w, cells_h, layout.scale)
        .into_iter()
        .find(|(_, _, rect)| rect.contains(content_x, content_y))
        .map(|(_, hit, _)| hit)
}

pub(in crate::panel) fn candidate_header_rects(layout: &KeyboardLayout) -> [PanelRect; 3] {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let y = layout.strip_top_px();
    let h = layout.strip_height_px;
    let collapse_w = CANDIDATE_COLLAPSE_PT * scale;
    let tab_w = CANDIDATE_TAB_PT * scale;
    if layout.thumb_side == ThumbSide::Left {
        let tabs_right = w;
        [
            PanelRect {
                x: (tabs_right - tab_w * 2.0).max(collapse_w),
                y,
                w: tab_w,
                h,
            },
            PanelRect {
                x: (tabs_right - tab_w).max(collapse_w),
                y,
                w: tab_w,
                h,
            },
            PanelRect {
                x: 0.0,
                y,
                w: collapse_w,
                h,
            },
        ]
    } else {
        let tabs_right = (w - collapse_w).max(0.0);
        [
            PanelRect {
                x: (tabs_right - tab_w * 2.0).max(0.0),
                y,
                w: tab_w,
                h,
            },
            PanelRect {
                x: (tabs_right - tab_w).max(0.0),
                y,
                w: tab_w,
                h,
            },
            PanelRect {
                x: tabs_right,
                y,
                w: collapse_w,
                h,
            },
        ]
    }
}

pub(in crate::panel) fn candidate_side_rects(layout: &KeyboardLayout) -> [PanelRect; 3] {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let top = layout.strip_bottom_px();
    let side_w = CANDIDATE_SIDE_PT * scale;
    let slot_h = ((h - top) / 3.0).max(1.0);
    let x = if layout.thumb_side == ThumbSide::Left {
        0.0
    } else {
        (w - side_w).max(0.0)
    };
    [
        PanelRect {
            x,
            y: top,
            w: side_w,
            h: slot_h,
        },
        PanelRect {
            x,
            y: top + slot_h,
            w: side_w,
            h: slot_h,
        },
        PanelRect {
            x,
            y: top + slot_h * 2.0,
            w: side_w,
            h: slot_h,
        },
    ]
}

pub(in crate::panel) fn layout_candidate_cells(
    candidates: &[DisplayCandidate],
    body_w: f32,
    scale: f32,
    text_scale: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> (Vec<PanelRect>, f32) {
    let ts = text_scale.clamp(0.75, 1.5);
    let min_w = body_w / CANDIDATE_MAX_PER_ROW as f32;
    let row_h = CANDIDATE_ROW_PT * ts * scale;
    let pad = 14.0 * scale;
    let cloud_w_px = (16.0 * ts + 4.0) * scale;
    let wstyle = text_style(
        19.0 * ts,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );
    let gstyle = text_style(
        11.0 * ts,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );

    let mut cells: Vec<PanelRect> = Vec::with_capacity(candidates.len());
    let mut row_start = 0usize;
    let mut used = 0.0f32;
    let mut top = 0.0f32;

    let finish_row = |cells: &mut [PanelRect], start: usize, used_w: f32, y: f32| {
        let count = cells.len().saturating_sub(start);
        if count == 0 {
            return;
        }
        let extra = (body_w - used_w).max(0.0) / count as f32;
        let mut x = 0.0;
        for cell in &mut cells[start..] {
            let nw = cell.w + extra;
            *cell = PanelRect {
                x,
                y,
                w: nw,
                h: row_h,
            };
            x += nw;
        }
    };

    for cand in candidates {
        let ww =
            painter.measure(&cand.word, &wstyle).width + if cand.cloud { cloud_w_px } else { 0.0 };
        let gw = if cand.gloss.is_empty() {
            0.0
        } else {
            painter.measure(&cand.gloss, &gstyle).width
        };
        let cell_w = (ww.max(gw) + pad * 2.0).clamp(min_w, body_w);
        if used + cell_w > body_w + 0.5 && cells.len() > row_start {
            finish_row(&mut cells, row_start, used, top);
            row_start = cells.len();
            used = 0.0;
            top += row_h;
        }
        cells.push(PanelRect {
            x: 0.0,
            y: 0.0,
            w: cell_w,
            h: row_h,
        });
        used += cell_w;
    }
    if cells.len() > row_start {
        finish_row(&mut cells, row_start, used, top);
        top += row_h;
    }
    (cells, top)
}
