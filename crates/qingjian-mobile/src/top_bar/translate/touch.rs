//! 快捷翻译条触摸交互与无障碍节点导出。

use bamboo_slip::{FontWeight, TextPainter, TouchEvent, TouchPhase};

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::KeyboardLayout;
use crate::panel::chrome::text_style;
use crate::theme::MobilePalette;
use crate::top_bar::TopBarAction;
use crate::top_bar::translate::draw::TranslateBarGeom;
use crate::top_bar::translate::{CLEAR_PT, PickingSide, TranslateBarState, TranslateLanguage};

/// 处理落在快捷翻译条上的触摸事件，返回 `(haptic, needs_render, actions)`。
pub(crate) fn handle_translate_bar_touch(
    state: &mut TranslateBarState,
    event: TouchEvent,
    layout: &KeyboardLayout,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> (bool, bool, Vec<TopBarAction>) {
    let scale = layout.scale;
    let geom = TranslateBarGeom::compute(layout);
    let mut actions = Vec::new();

    match event.phase {
        TouchPhase::Down => {
            state.active_pointer = Some(event.id);
            (false, false, actions)
        }
        TouchPhase::Move => (false, false, actions),
        TouchPhase::Cancel => {
            if state.active_pointer == Some(event.id) {
                state.active_pointer = None;
            }
            (false, false, actions)
        }
        TouchPhase::Up => {
            state.active_pointer = None;
            let x = event.x;
            let y = event.y;

            if let Some(picking) = state.picking {
                if x > geom.button_left {
                    state.picking = None;
                    return (true, true, actions);
                }
                if x >= geom.box_left && x <= geom.box_right {
                    let pad = 4.0 * scale;
                    let inner_left = geom.box_left + pad;
                    let slot_w = (geom.box_right - geom.box_left - pad * 2.0)
                        / TranslateLanguage::ALL.len() as f32;
                    let idx = ((x - inner_left) / slot_w)
                        .floor()
                        .clamp(0.0, (TranslateLanguage::ALL.len() - 1) as f32)
                        as usize;
                    let chosen = TranslateLanguage::ALL[idx];
                    if state.pick_language(picking, chosen) {
                        actions.push(TopBarAction::TranslateLanguagesChanged {
                            source: state.source_lang.code(),
                            target: state.target_lang.code(),
                        });
                    }
                    return (true, true, actions);
                }
                return (false, false, actions);
            }

            // 右侧「取消 / 确定」
            if x > geom.button_left {
                if state.text.is_empty() {
                    actions.push(TopBarAction::TranslateCancel);
                } else {
                    actions.push(TopBarAction::TranslateConfirm);
                }
                return (true, true, actions);
            }
            // 左：源语胶囊
            if x >= geom.box_left && x < geom.source_right {
                state.picking = Some(PickingSide::Source);
                return (true, true, actions);
            }
            // 中：⇄ 互换
            if x >= geom.source_right && x < geom.swap_right {
                state.swap_languages();
                actions.push(TopBarAction::TranslateLanguagesChanged {
                    source: state.source_lang.code(),
                    target: state.target_lang.code(),
                });
                return (true, true, actions);
            }
            // 右：目标语胶囊
            if x >= geom.swap_right && x <= geom.target_right + 4.0 * scale {
                state.picking = Some(PickingSide::Target);
                return (true, true, actions);
            }
            // 清空图标
            if !state.text.is_empty() && x > geom.box_right - CLEAR_PT * scale && x < geom.box_right
            {
                state.text.clear();
                actions.push(TopBarAction::TranslateCleared);
                return (true, true, actions);
            }
            // 点输入框内文字定位光标
            if !state.text.is_empty()
                && x > geom.text_left
                && y >= geom.box_top
                && y <= geom.box_bottom
            {
                actions.push(TopBarAction::CursorMoved);
                place_cursor(state, x, painter, palette, scale);
                return (false, true, actions);
            }
            (false, false, actions)
        }
    }
}

fn place_cursor(
    state: &mut TranslateBarState,
    x: f32,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    scale: f32,
) {
    let style = text_style(
        15.5,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );
    let chars: Vec<char> = state.text.as_str().chars().collect();
    let start = state.drawn_start.min(chars.len());
    let mut visible = String::new();
    let lead = usize::from(start > 0);
    if start > 0 {
        visible.push('…');
    }
    for &c in &chars[start..] {
        visible.push(c);
    }
    let edges = painter.char_edges(&visible, &style);
    let rel_x = (x - state.drawn_left).max(0.0);
    let mut best = start;
    let mut best_dist = f32::INFINITY;
    for offset in 0..=(chars.len() - start) {
        let edge = edges.get(lead + offset).copied().unwrap_or(0.0);
        let dist = (edge - rel_x).abs();
        if dist <= best_dist {
            best_dist = dist;
            best = start + offset;
        }
    }
    state.text.set_cursor(best);
}

/// 导出快捷翻译条无障碍节点。
pub(crate) fn translate_bar_accessibility_nodes(
    layout: &KeyboardLayout,
    state: &TranslateBarState,
    next_id: &mut u32,
) -> Vec<AccessibilityNode> {
    let scale = layout.scale;
    let geom = TranslateBarGeom::compute(layout);
    let mut nodes = Vec::with_capacity(8);
    let mut push = |label: String, x: f32, y: f32, width: f32, height: f32, active: bool| {
        nodes.push(AccessibilityNode {
            id: *next_id,
            label,
            role: AccessibilityRole::Button,
            x,
            y,
            width,
            height,
            active,
        });
        *next_id += 1;
    };

    if let Some(mode) = state.picking {
        let current = match mode {
            PickingSide::Source => state.source_lang,
            PickingSide::Target => state.target_lang,
        };
        let pad = 4.0 * scale;
        let inner_left = geom.box_left + pad;
        let slot_w =
            (geom.box_right - geom.box_left - pad * 2.0) / TranslateLanguage::ALL.len() as f32;
        for (i, lang) in TranslateLanguage::ALL.into_iter().enumerate() {
            push(
                lang.label().to_owned(),
                inner_left + slot_w * i as f32,
                geom.box_top,
                slot_w,
                geom.box_bottom - geom.box_top,
                lang == current,
            );
        }
        push(
            "返回".to_owned(),
            geom.button_left,
            0.0,
            geom.width - geom.button_left,
            geom.height,
            false,
        );
        return nodes;
    }

    push(
        format!("源语言 {}", state.source_lang.label()),
        geom.source_left,
        geom.chip_top,
        geom.source_right - geom.source_left,
        geom.chip_bottom - geom.chip_top,
        false,
    );
    push(
        "互换语言".to_owned(),
        geom.source_right,
        geom.chip_top,
        geom.swap_right - geom.source_right,
        geom.chip_bottom - geom.chip_top,
        false,
    );
    push(
        format!("目标语言 {}", state.target_lang.label()),
        geom.swap_right,
        geom.chip_top,
        geom.target_right - geom.swap_right,
        geom.chip_bottom - geom.chip_top,
        false,
    );
    if !state.text.is_empty() {
        push(
            "清空翻译原文".to_owned(),
            geom.box_right - CLEAR_PT * scale,
            geom.box_top,
            CLEAR_PT * scale,
            geom.box_bottom - geom.box_top,
            false,
        );
    }
    push(
        if state.text.is_empty() {
            "取消".to_owned()
        } else {
            "确定".to_owned()
        },
        geom.button_left,
        0.0,
        geom.width - geom.button_left,
        geom.height,
        !state.text.is_empty(),
    );
    nodes
}
