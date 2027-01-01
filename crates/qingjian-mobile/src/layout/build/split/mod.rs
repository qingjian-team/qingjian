//! 分体键盘按行排版引擎。

mod align;
mod row;

pub(in crate::layout) use align::HalfAlign;
pub(in crate::layout) use row::SplitRow;

use crate::layout::KeySlot;
use crate::layout::build::key_spec::KeySpec;
use crate::layout::keyboard::{BOTTOM_PADDING_PT, EDGE_PT, GAP_X_PT, GAP_Y_PT, TOP_PADDING_PT};
use crate::layout::split::{SPLIT_SIDE_UNITS, split_side_width_px};

/// 按字符下标切片（`MIDDLE_HINTS_ZH` / `MIDDLE_HINTS_JA` 含多字节全角字符，不能按字节切片）。
pub(in crate::layout) fn char_slice(s: &str, start: usize, end: usize) -> String {
    s.chars()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect()
}

/// 将分体行序列排版为像素级 `KeySlot` 列表。
pub(in crate::layout) fn layout_split_rows(
    rows: &[SplitRow],
    width_px: f32,
    top_px: f32,
    height_px: f32,
    scale: f32,
    gap_percent: u16,
) -> Vec<KeySlot> {
    let edge = EDGE_PT * scale;
    let gap_x = GAP_X_PT * scale;
    let gap_y = GAP_Y_PT * scale;
    let top_pad = TOP_PADDING_PT * scale;
    let bottom_pad = BOTTOM_PADDING_PT * scale;
    let side_w_px = split_side_width_px(width_px, scale, gap_percent);
    let left_origin = edge;
    let right_origin = width_px - edge - side_w_px;
    let base_unit = (side_w_px / SPLIT_SIDE_UNITS).max(1.0);
    let row_count = rows.len().max(1) as f32;
    let row_h = ((height_px - top_pad - bottom_pad) / row_count).max(28.0 * scale);

    let mut slots = Vec::with_capacity(40);
    let mut id = 0usize;

    let push_slot = |slots: &mut Vec<KeySlot>,
                     id: &mut usize,
                     spec: &KeySpec,
                     x: f32,
                     y: f32,
                     width: f32,
                     height: f32| {
        slots.push(KeySlot {
            id: *id,
            label: spec.label.clone(),
            sub_label: spec.sub_label.clone(),
            top_hint: spec.top_hint.clone(),
            bottom_hint: spec.bottom_hint.clone(),
            style: spec.style,
            popup: spec.popup,
            action: spec.action.clone(),
            x,
            y,
            width,
            height,
        });
        *id += 1;
    };

    for (row_idx, row) in rows.iter().enumerate() {
        let y = top_px + top_pad + row_idx as f32 * row_h + gap_y * 0.5;
        let h = (row_h - gap_y).max(1.0);

        match row {
            SplitRow::Halves {
                left,
                left_align,
                right,
                right_align,
            } => {
                for (keys, origin, align, is_left) in [
                    (left, left_origin, *left_align, true),
                    (right, right_origin, *right_align, false),
                ] {
                    let total_weight: f32 = keys.iter().map(|k| k.weight).sum();
                    // Inward 仅在外缘（A / L 侧）留出 0.35u 缩进，内缘（G）仍与 T / Y / V 齐平不侵占中缝
                    let (avail_w, outer_inset) = if align == HalfAlign::Inward {
                        let inset = base_unit * 0.35;
                        ((side_w_px - inset).max(1.0), inset)
                    } else {
                        (side_w_px, 0.0)
                    };
                    // 单侧超 5 单位（如带分号双拼或日语 6 键右半行）或 Inward 缩进时按可用宽等比排布
                    let unit = if align == HalfAlign::Inward || total_weight > SPLIT_SIDE_UNITS {
                        (avail_w / total_weight).max(1.0)
                    } else {
                        base_unit
                    };
                    let used_w = total_weight * unit;
                    let extra = (avail_w - used_w).max(0.0);
                    let mut cursor = origin
                        + match align {
                            HalfAlign::Start => 0.0,
                            HalfAlign::Center => extra * 0.5,
                            HalfAlign::End => extra,
                            HalfAlign::Inward => {
                                if is_left {
                                    outer_inset
                                } else {
                                    0.0
                                }
                            }
                        };
                    for spec in keys {
                        let key_w = spec.weight * unit;
                        push_slot(
                            &mut slots,
                            &mut id,
                            spec,
                            cursor + gap_x,
                            y,
                            (key_w - gap_x * 2.0).max(1.0),
                            h,
                        );
                        cursor += key_w;
                    }
                }
            }
            SplitRow::SpanningBottom { left, space, right } => {
                let left_w: f32 = left.iter().map(|k| k.weight).sum();
                let left_unit = if left_w > SPLIT_SIDE_UNITS {
                    (side_w_px / left_w).max(1.0)
                } else {
                    base_unit
                };
                let mut cursor = left_origin;
                for spec in left {
                    let key_w = spec.weight * left_unit;
                    push_slot(
                        &mut slots,
                        &mut id,
                        spec,
                        cursor + gap_x,
                        y,
                        (key_w - gap_x * 2.0).max(1.0),
                        h,
                    );
                    cursor += key_w;
                }
                let left_end_x = cursor;

                let right_w: f32 = right.iter().map(|k| k.weight).sum();
                let right_unit = if right_w > SPLIT_SIDE_UNITS {
                    (side_w_px / right_w).max(1.0)
                } else {
                    base_unit
                };
                let right_total_px = right_w * right_unit;
                let right_start_x = (width_px - edge) - right_total_px;

                push_slot(
                    &mut slots,
                    &mut id,
                    space,
                    left_end_x + gap_x,
                    y,
                    ((right_start_x - left_end_x) - gap_x * 2.0).max(1.0),
                    h,
                );

                let mut right_cursor = right_start_x;
                for spec in right {
                    let key_w = spec.weight * right_unit;
                    push_slot(
                        &mut slots,
                        &mut id,
                        spec,
                        right_cursor + gap_x,
                        y,
                        (key_w - gap_x * 2.0).max(1.0),
                        h,
                    );
                    right_cursor += key_w;
                }
            }
        }
    }

    slots
}
