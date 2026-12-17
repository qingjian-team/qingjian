//! 剪贴板与常用语面板的无障碍节点。

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::KeyboardLayout;
use crate::panel::clipboard::data::ClipboardData;
use crate::panel::clipboard::draw::clipboard_list_rect;
use crate::panel::clipboard::layout::clipboard_card_rects;
use crate::panel::clipboard::layout::clipboard_header_rects;
use crate::panel::clipboard::layout::phrase_group_bar_rect;
use crate::panel::clipboard::layout::phrase_group_rects;
use crate::theme::MobilePalette;
use bamboo_slip::TextPainter;

/// 导出剪贴板 / 常用语面板无障碍节点（含顶栏、分组标签、可见卡片与展开操作按钮）。
#[allow(clippy::too_many_arguments)]
pub fn clipboard_accessibility_nodes(
    layout: &KeyboardLayout,
    data: &ClipboardData,
    tab: usize,
    group_idx: usize,
    group_scroll_px: f32,
    expanded: Option<usize>,
    scroll_y: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> Vec<AccessibilityNode> {
    let [back_r, clip_r, phrase_r, right_r] = clipboard_header_rects(layout);
    let showing_phrases = tab == 1;
    let mut nodes: Vec<AccessibilityNode> = [
        ("返回", back_r, false),
        ("剪贴板", clip_r, !showing_phrases),
        ("常用语", phrase_r, showing_phrases),
        (
            if showing_phrases {
                "新增常用语"
            } else {
                "清空"
            },
            right_r,
            false,
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (label, r, active))| AccessibilityNode {
        id: 1400 + i as u32,
        label: label.to_owned(),
        role: AccessibilityRole::Button,
        x: r.x,
        y: r.y,
        width: r.w,
        height: r.h,
        active,
    })
    .collect();
    let mut next_id = 1410_u32;

    if showing_phrases {
        let bar = phrase_group_bar_rect(layout);
        for (gi, (name, r)) in data
            .groups
            .iter()
            .zip(phrase_group_rects(
                layout,
                &data.groups,
                group_scroll_px,
                painter,
                palette,
            ))
            .enumerate()
        {
            if r.x + r.w <= bar.x || r.x >= bar.x + bar.w {
                continue;
            }
            nodes.push(AccessibilityNode {
                id: next_id,
                label: name.clone(),
                role: AccessibilityRole::Button,
                x: r.x,
                y: r.y,
                width: r.w,
                height: r.h,
                active: gi == group_idx,
            });
            next_id += 1;
        }
    }

    let list_r = clipboard_list_rect(layout, showing_phrases);
    let shown_phrases = if showing_phrases {
        data.phrases_in_group(group_idx)
    } else {
        Vec::new()
    };
    let (rects, _) = clipboard_card_rects(layout, data, showing_phrases, group_idx, expanded);
    for (i, (rect, body_h)) in rects.into_iter().enumerate() {
        let top = list_r.y + rect.y - scroll_y;
        let bottom = top + rect.h;
        if bottom <= list_r.y || top >= list_r.y + list_r.h {
            continue;
        }
        let label = if showing_phrases {
            shown_phrases
                .get(i)
                .map(|p| p.text.chars().take(40).collect::<String>())
                .unwrap_or_default()
        } else if let Some(clip) = data.clips.get(i) {
            if clip.image_path.is_some() && clip.text.is_empty() {
                "图片".to_owned()
            } else {
                clip.text.chars().take(40).collect()
            }
        } else {
            String::new()
        };
        if !label.is_empty() {
            let vis_top = top.max(list_r.y);
            let vis_bottom = (top + body_h).min(list_r.y + list_r.h);
            if vis_bottom > vis_top {
                let toggle_w = (36.0 * layout.scale).min(rect.w * 0.5);
                let body_w = (rect.w - toggle_w).max(1.0);
                nodes.push(AccessibilityNode {
                    id: next_id,
                    label,
                    role: AccessibilityRole::Button,
                    x: rect.x,
                    y: vis_top,
                    width: body_w,
                    height: vis_bottom - vis_top,
                    active: expanded == Some(i),
                });
                next_id += 1;
                nodes.push(AccessibilityNode {
                    id: next_id,
                    label: if expanded == Some(i) {
                        "收起".to_owned()
                    } else {
                        "展开".to_owned()
                    },
                    role: AccessibilityRole::Button,
                    x: rect.x + body_w,
                    y: vis_top,
                    width: toggle_w,
                    height: vis_bottom - vis_top,
                    active: expanded == Some(i),
                });
                next_id += 1;
            }
        }
        if expanded == Some(i) {
            let act_top = (top + body_h).max(list_r.y);
            let act_bottom = bottom.min(list_r.y + list_r.h);
            if act_bottom > act_top {
                let actions: &[&str] = if showing_phrases {
                    &["编辑", "移至首位", "删除"]
                } else if data
                    .clips
                    .get(i)
                    .and_then(|c| c.image_path.as_ref())
                    .is_some()
                {
                    &["保存相册", "删除"]
                } else {
                    &["编辑", "常用语", "拆词", "删除"]
                };
                let each = rect.w / actions.len() as f32;
                for (ai, action_label) in actions.iter().enumerate() {
                    nodes.push(AccessibilityNode {
                        id: next_id,
                        label: (*action_label).to_owned(),
                        role: AccessibilityRole::Button,
                        x: rect.x + ai as f32 * each,
                        y: act_top,
                        width: each,
                        height: act_bottom - act_top,
                        active: false,
                    });
                    next_id += 1;
                }
            }
        }
    }
    nodes
}
