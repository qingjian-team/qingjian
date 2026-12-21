//! 常用语 / 剪贴板内联编辑条触摸交互与无障碍节点导出。

use bamboo_slip::{FontWeight, TextPainter, TouchEvent, TouchPhase};

use crate::accessibility::{AccessibilityNode, AccessibilityRole};
use crate::layout::KeyboardLayout;
use crate::panel::chrome::text_style;
use crate::theme::MobilePalette;
use crate::top_bar::TopBarAction;
use crate::top_bar::phrase_editor::draw::PhraseEditorGeom;
use crate::top_bar::phrase_editor::wrap::{hit_char_index, wrap_text};
use crate::top_bar::phrase_editor::{EditorField, EditorTarget, NEW_GROUP_PT, PhraseEditorState};

/// 处理落在常用语 / 剪贴板编辑条上的触摸事件，返回 `(haptic, needs_render, actions)`。
pub(crate) fn handle_phrase_editor_touch(
    state: &mut PhraseEditorState,
    event: TouchEvent,
    layout: &KeyboardLayout,
    painter: &mut TextPainter,
    palette: &MobilePalette,
) -> (bool, bool, Vec<TopBarAction>) {
    let scale = layout.scale;
    let geom = PhraseEditorGeom::compute(layout, state);
    let in_text = event.y > geom.title_h && event.y < geom.text_bottom;
    let mut actions = Vec::new();

    match event.phase {
        TouchPhase::Down => {
            state.active_pointer = Some(event.id);
            state.dragging_pointer =
                (in_text && state.field == EditorField::Text).then_some(event.id);
            (false, false, actions)
        }
        TouchPhase::Move => {
            if state.dragging_pointer == Some(event.id) && !state.text.is_empty() {
                actions.push(TopBarAction::CursorMoved);
                let moved = place_cursor(state, event.x, event.y, &geom, painter, palette, scale);
                return (false, moved, actions);
            }
            (false, false, actions)
        }
        TouchPhase::Cancel => {
            if state.active_pointer == Some(event.id) {
                state.active_pointer = None;
            }
            if state.dragging_pointer == Some(event.id) {
                state.dragging_pointer = None;
            }
            (false, false, actions)
        }
        TouchPhase::Up => {
            let was_dragging = state.dragging_pointer == Some(event.id);
            state.active_pointer = None;
            state.dragging_pointer = None;
            let x = event.x;
            let y = event.y;

            // 顶栏左：收起取消；顶栏右：完成保存
            if y < geom.title_h && x < 64.0 * scale {
                actions.push(TopBarAction::CancelPhrase {
                    is_phrase: !state.is_clip(),
                });
                return (true, true, actions);
            }
            if y < geom.title_h && x > geom.width - 72.0 * scale {
                match state.target {
                    EditorTarget::Phrase { index } => actions.push(TopBarAction::SavePhrase {
                        index,
                        text: state.text.as_str().to_owned(),
                        group: state.chosen_group(),
                        code: state.code.as_str().to_owned(),
                    }),
                    EditorTarget::Clip { index } => actions.push(TopBarAction::SaveClip {
                        index,
                        text: state.text.as_str().to_owned(),
                    }),
                }
                return (true, true, actions);
            }

            if state.is_clip() {
                if y > geom.title_h {
                    switch_focus(state, EditorField::Text, &mut actions);
                    actions.push(TopBarAction::CursorMoved);
                    place_cursor(state, x, y, &geom, painter, palette, scale);
                    return (!was_dragging, true, actions);
                }
                return (false, false, actions);
            }

            let fields_top = geom.height - (geom.fields_h + 6.0 * scale);
            if y > fields_top && x < geom.width * 0.5 {
                switch_focus(state, EditorField::Code, &mut actions);
                return (true, true, actions);
            }
            if y > fields_top && state.creating_group && state.field != EditorField::Group {
                switch_focus(state, EditorField::Group, &mut actions);
                return (true, true, actions);
            }
            if y > fields_top && !state.creating_group && x > geom.width - NEW_GROUP_PT * scale {
                state.creating_group = true;
                state.new_group.clear();
                switch_focus(state, EditorField::Group, &mut actions);
                return (true, true, actions);
            }
            if y > fields_top {
                if state.creating_group {
                    state.creating_group = false;
                    switch_focus(state, EditorField::Text, &mut actions);
                } else {
                    let count = state.groups.len().max(1);
                    state.group_index = (state.group_index + 1) % count;
                }
                return (true, true, actions);
            }
            if y > geom.title_h {
                switch_focus(state, EditorField::Text, &mut actions);
                actions.push(TopBarAction::CursorMoved);
                place_cursor(state, x, y, &geom, painter, palette, scale);
                return (!was_dragging, true, actions);
            }
            (false, false, actions)
        }
    }
}

/// 切换聚焦格位，触发组句收尾与输入码模式同步。
pub(crate) fn switch_focus(
    state: &mut PhraseEditorState,
    to: EditorField,
    actions: &mut Vec<TopBarAction>,
) {
    if state.field == to {
        return;
    }
    let was_code = state.code_focused();
    state.field = to;
    actions.push(TopBarAction::CursorMoved);
    if was_code != state.code_focused() {
        actions.push(TopBarAction::SetCodeInputMode(state.code_focused()));
    }
}

fn place_cursor(
    state: &mut PhraseEditorState,
    x: f32,
    y: f32,
    geom: &PhraseEditorGeom,
    painter: &mut TextPainter,
    palette: &MobilePalette,
    scale: f32,
) -> bool {
    if state.text.is_empty() {
        return false;
    }
    let body_style = text_style(
        15.5,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );
    let lines = wrap_text(painter, state.text.as_str(), &body_style, geom.text_width);
    let line_h = body_style.line_height.max(18.0 * scale);
    let idx = hit_char_index(
        &lines,
        x - geom.text_left,
        y - geom.text_top + state.text_scroll_px,
        line_h,
    );
    state.text.set_cursor(idx)
}

/// 导出常用语 / 剪贴板编辑条的无障碍节点。
pub(crate) fn phrase_editor_accessibility_nodes(
    layout: &KeyboardLayout,
    state: &PhraseEditorState,
    next_id: &mut u32,
) -> Vec<AccessibilityNode> {
    let scale = layout.scale;
    let geom = PhraseEditorGeom::compute(layout, state);
    let mut nodes = Vec::with_capacity(6);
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

    push(
        "收起".to_owned(),
        0.0,
        0.0,
        64.0 * scale,
        geom.title_h,
        false,
    );
    push(
        "完成".to_owned(),
        (geom.width - 72.0 * scale).max(0.0),
        0.0,
        72.0 * scale,
        geom.title_h,
        true,
    );
    push(
        if state.is_clip() {
            "编辑剪贴板正文".to_owned()
        } else {
            "常用语正文".to_owned()
        },
        geom.box_left,
        geom.box_top,
        geom.box_right - geom.box_left,
        geom.text_bottom - geom.box_top,
        state.field == EditorField::Text,
    );

    if !state.is_clip() {
        let fields_y = geom.text_bottom;
        let center_x = geom.box_center_x();
        push(
            "输入码".to_owned(),
            geom.box_left,
            fields_y,
            center_x - geom.box_left,
            geom.fields_h,
            state.field == EditorField::Code,
        );
        if state.creating_group {
            push(
                "新分组名".to_owned(),
                center_x,
                fields_y,
                geom.box_right - center_x,
                geom.fields_h,
                state.field == EditorField::Group,
            );
        } else {
            let new_w = NEW_GROUP_PT * scale;
            let split = (geom.width - new_w).max(center_x);
            push(
                format!("目录 {}", state.current_group()),
                center_x,
                fields_y,
                (split - center_x).max(1.0),
                geom.fields_h,
                false,
            );
            push(
                "新建分组".to_owned(),
                split,
                fields_y,
                (geom.width - split).max(1.0),
                geom.fields_h,
                false,
            );
        }
    }
    nodes
}
