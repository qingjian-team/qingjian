//! 剪贴板与常用语面板的点按命中。

use crate::layout::KeyboardLayout;
use crate::panel::clipboard::data::ClipboardData;
use crate::panel::clipboard::draw::clipboard_list_rect;
use crate::panel::clipboard::layout::clipboard_card_rects;
use crate::panel::clipboard::layout::clipboard_header_rects;
use crate::panel::clipboard::layout::phrase_group_bar_rect;
use crate::panel::clipboard::layout::phrase_group_rects;
use crate::panel::hit::PanelHit;
use crate::theme::MobilePalette;
use bamboo_slip::TextPainter;

/// 命中剪贴板卡片下标（用于启动左滑删除）。
pub fn clipboard_card_at(
    layout: &KeyboardLayout,
    data: &ClipboardData,
    expanded: Option<usize>,
    scroll_y: f32,
    px: f32,
    py: f32,
) -> Option<usize> {
    let list_r = clipboard_list_rect(layout, false);
    if !list_r.contains(px, py) {
        return None;
    }
    let content_y = py - list_r.y + scroll_y;
    let (rects, _) = clipboard_card_rects(layout, data, false, 0, expanded);
    rects.iter().position(|(r, _)| {
        px >= r.x && px <= r.x + r.w && content_y >= r.y && content_y < r.y + r.h
    })
}

/// 剪贴板 / 常用语面板点击命中测试。
#[allow(clippy::too_many_arguments)]
pub fn hit_clipboard_panel(
    layout: &KeyboardLayout,
    data: &ClipboardData,
    tab: usize,
    group_idx: usize,
    group_scroll_px: f32,
    expanded: Option<usize>,
    scroll_y: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    px: f32,
    py: f32,
) -> Option<PanelHit> {
    let showing_phrases = tab == 1;
    let [back_r, clip_r, phrase_r, right_r] = clipboard_header_rects(layout);
    if back_r.contains(px, py) {
        return Some(PanelHit::Close);
    }
    if clip_r.contains(px, py) {
        return Some(PanelHit::ClipboardSwitchTab(0));
    }
    if phrase_r.contains(px, py) {
        return Some(PanelHit::ClipboardSwitchTab(1));
    }
    if right_r.contains(px, py) {
        return Some(if showing_phrases {
            PanelHit::PhraseAdd
        } else {
            PanelHit::ClipboardClearTap
        });
    }

    if showing_phrases {
        let bar = phrase_group_bar_rect(layout);
        if bar.contains(px, py) {
            for (gi, rect) in
                phrase_group_rects(layout, &data.groups, group_scroll_px, painter, palette)
                    .into_iter()
                    .enumerate()
            {
                if rect.contains(px, py) {
                    return Some(PanelHit::PhraseSelectGroup(gi));
                }
            }
            return None;
        }
    }

    let list_r = clipboard_list_rect(layout, showing_phrases);
    if !list_r.contains(px, py) {
        return None;
    }
    let shown_phrases = if showing_phrases {
        data.phrases_in_group(group_idx)
    } else {
        Vec::new()
    };
    let (rects, _) = clipboard_card_rects(layout, data, showing_phrases, group_idx, expanded);
    let content_y = py - list_r.y + scroll_y;
    let (idx, &(rect, body_h)) = rects.iter().enumerate().find(|(_, (r, _))| {
        px >= r.x && px <= r.x + r.w && content_y >= r.y && content_y < r.y + r.h
    })?;

    let scale = layout.scale;
    let local_y = content_y - rect.y;
    if expanded == Some(idx) && local_y >= body_h {
        let local_x = (px - rect.x).clamp(0.0, rect.w - 1.0);
        if showing_phrases {
            let global_idx = shown_phrases[idx].global_index;
            let action_idx = (local_x / (rect.w / 3.0)).floor() as usize;
            return Some(match action_idx {
                0 => PanelHit::PhraseEdit(global_idx),
                1 => PanelHit::PhraseMoveTop(global_idx),
                _ => PanelHit::PhraseDelete(global_idx),
            });
        } else if let Some(path) = data.clips[idx].image_path.clone() {
            let action_idx = (local_x / (rect.w * 0.5)).floor() as usize;
            return Some(if action_idx == 0 {
                PanelHit::ClipSaveImage(path)
            } else {
                PanelHit::ClipDelete(idx)
            });
        } else {
            let action_idx = (local_x / (rect.w / 4.0)).floor() as usize;
            return Some(match action_idx {
                0 => PanelHit::ClipEdit(idx),
                1 => PanelHit::ClipSavePhrase(idx),
                2 => PanelHit::ClipOpenPieces(idx),
                _ => PanelHit::ClipDelete(idx),
            });
        }
    }

    let toggle_w = 36.0 * scale;
    if px >= rect.x + rect.w - toggle_w {
        return Some(PanelHit::ClipboardToggleExpand(idx));
    }

    if showing_phrases {
        Some(PanelHit::CommitItem(shown_phrases[idx].text.clone()))
    } else if let Some(path) = data.clips[idx].image_path.clone() {
        Some(PanelHit::ClipCommitImage(path))
    } else {
        let text = data.clips[idx].text.clone();
        (!text.is_empty()).then_some(PanelHit::CommitItem(text))
    }
}
