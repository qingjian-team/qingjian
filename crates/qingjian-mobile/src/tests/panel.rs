//! 覆盖面板：工具栏、键盘选择、符号面板、候选网格、编辑板、功能面板、语音面板与按住连发。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::panel::{ActivePanel, CatalogKind, ToolbarAction, expand_button_rect, toolbar_buttons};
use crate::{
    AccessibilityRole, CursorDirection, EditAction, KeyAction, ShellCommand, SurfaceMetrics,
};

use super::{find_key_center, sample_keyboard, tap_at};

#[test]
fn toolbar_panels_layout_picker_catalog_and_candidate_grid() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.render().expect("initial render");

    // 1) 工具栏点「键盘」打开布局选择面板，验证渲染
    let picker_btn = toolbar_buttons(kb.layout(), false)
        .into_iter()
        .find(|b| b.action == ToolbarAction::LayoutPicker)
        .expect("layout picker button");
    tap_at(
        &mut kb,
        1,
        picker_btn.x + picker_btn.width * 0.5,
        picker_btn.y + picker_btn.height * 0.5,
        10,
    );
    assert_eq!(*kb.active_panel(), ActivePanel::LayoutPicker);
    let dirty = kb.render().expect("picker render");
    assert!(!dirty.is_empty());

    // 2) 工具栏点「表情」打开 Emoji 面板并可渲染与点选上屏
    kb.close_panel();
    let emoji_btn = toolbar_buttons(kb.layout(), false)
        .into_iter()
        .find(|b| b.action == ToolbarAction::Emoji)
        .expect("emoji button");
    tap_at(
        &mut kb,
        2,
        emoji_btn.x + emoji_btn.width * 0.5,
        emoji_btn.y + emoji_btn.height * 0.5,
        100,
    );
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Catalog {
            kind: CatalogKind::Emoji,
            ..
        }
    ));
    let dirty_emoji = kb.render().expect("emoji panel render");
    assert!(!dirty_emoji.is_empty());

    // 点击网格首格应提交一个非空 Emoji
    let (w, _) = kb.size();
    let strip_h = kb.layout().strip_height_px;
    let cmds = tap_at(&mut kb, 3, w as f32 * 0.35, strip_h + 40.0, 180);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, ShellCommand::CommitText(s) if !s.is_empty())),
        "点击 Emoji 面板应上屏表情: {cmds:?}"
    );

    // 3) 工具栏点「收起」发出 HideKeyboard
    kb.close_panel();
    let hide_btn = toolbar_buttons(kb.layout(), false)
        .into_iter()
        .find(|b| b.action == ToolbarAction::HideKeyboard)
        .expect("hide button");
    let hide_cmds = tap_at(
        &mut kb,
        4,
        hide_btn.x + hide_btn.width * 0.5,
        hide_btn.y + hide_btn.height * 0.5,
        260,
    );
    assert_eq!(hide_cmds, vec![ShellCommand::HideKeyboard]);

    // 4) 组句中点右端展开按钮打开候选网格并选词上屏
    for (i, ch) in "nihao".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        tap_at(&mut kb, 5, x, y, 320 + i as u64 * 30);
    }
    let (ex, ey, ew, eh) = expand_button_rect(kb.layout());
    tap_at(&mut kb, 6, ex + ew * 0.5, ey + eh * 0.5, 520);
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::CandidateGrid { .. }
    ));
    let grid_dirty = kb.render().expect("candidate grid render");
    assert!(!grid_dirty.is_empty());

    // 点选第一格候选词应上屏并自动关闭网格
    let pick_cmds = tap_at(&mut kb, 7, 60.0, strip_h + 30.0, 600);
    assert_eq!(pick_cmds, vec![ShellCommand::CommitText("你好".to_owned())]);
    assert_eq!(*kb.active_panel(), ActivePanel::None);
}

#[test]
fn edit_panel_and_accessibility_nodes_export() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    kb.set_toolbar_csv(Some("EMOJI,KEYBOARDS,SYMBOLS,EDIT"));

    // 正常软键盘状态下导出无障碍节点：应包含工具栏按钮与全部键帽
    let kb_nodes = kb.accessibility_nodes();
    assert!(
        kb_nodes
            .iter()
            .any(|n| n.role == AccessibilityRole::Button && n.label == "编辑")
    );
    assert!(
        kb_nodes
            .iter()
            .any(|n| n.role == AccessibilityRole::Key && n.label == "空格")
    );
    assert!(kb.accessibility_nodes_json().contains("\"role\":\"key\""));

    // 工具栏点「编辑」打开文字编辑板
    let edit_btn = kb_nodes
        .iter()
        .find(|n| n.role == AccessibilityRole::Button && n.label == "编辑")
        .expect("edit toolbar button");
    tap_at(
        &mut kb,
        1,
        edit_btn.x + edit_btn.width * 0.5,
        edit_btn.y + edit_btn.height * 0.5,
        10,
    );
    assert_eq!(
        *kb.active_panel(),
        ActivePanel::Edit {
            selecting: false,
            pressed: None,
        }
    );
    let dirty = kb.render().expect("edit panel render");
    assert!(!dirty.is_empty());

    // 编辑板无障碍节点应包含「开始选择」「粘贴」「全选」
    let edit_nodes = kb.accessibility_nodes();
    let select_node = edit_nodes
        .iter()
        .find(|n| n.label == "开始选择")
        .expect("select button node");
    let paste_node = edit_nodes
        .iter()
        .find(|n| n.label == "粘贴")
        .expect("paste button node");

    // 点「开始选择」进入选择态，再点方向盘左侧应发出带选区的 Move Left
    tap_at(
        &mut kb,
        2,
        select_node.x + select_node.width * 0.5,
        select_node.y + select_node.height * 0.5,
        60,
    );
    assert_eq!(
        *kb.active_panel(),
        ActivePanel::Edit {
            selecting: true,
            pressed: None,
        }
    );

    let left_cmds = tap_at(
        &mut kb,
        3,
        select_node.x - 40.0,
        select_node.y + select_node.height * 0.5,
        120,
    );
    assert_eq!(
        left_cmds,
        vec![ShellCommand::Edit(EditAction::Move {
            direction: CursorDirection::Left,
            selecting: true,
        })]
    );

    // 点「粘贴」发出 EditAction::Paste 并自动退出选择态
    let paste_cmds = tap_at(
        &mut kb,
        4,
        paste_node.x + paste_node.width * 0.5,
        paste_node.y + paste_node.height * 0.5,
        180,
    );
    assert_eq!(paste_cmds, vec![ShellCommand::Edit(EditAction::Paste)]);
    assert_eq!(
        *kb.active_panel(),
        ActivePanel::Edit {
            selecting: false,
            pressed: None,
        }
    );
}

#[test]
fn functions_panel_toolbar_customization_and_resize_handle() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.render().expect("initial render");

    // 1) 点工具栏最左「功能」打开功能面板
    let func_btn = toolbar_buttons(kb.layout(), false)
        .into_iter()
        .find(|b| b.action == ToolbarAction::Functions)
        .expect("functions button");
    tap_at(
        &mut kb,
        1,
        func_btn.x + func_btn.width * 0.5,
        func_btn.y + func_btn.height * 0.5,
        10,
    );
    assert_eq!(*kb.active_panel(), ActivePanel::functions(0));
    let dirty = kb.render().expect("functions panel render");
    assert!(!dirty.is_empty());

    // 切到「键盘设置」页签并关闭按键震动，发出 SetSetting 且后续触摸 haptic=false
    let nodes = kb.accessibility_nodes();
    let tab1 = nodes
        .iter()
        .find(|n| n.label == "键盘设置")
        .expect("tab1 node")
        .clone();
    tap_at(
        &mut kb,
        1,
        tab1.x + tab1.width * 0.5,
        tab1.y + tab1.height * 0.5,
        40,
    );
    assert_eq!(*kb.active_panel(), ActivePanel::functions(1));
    let toggle_nodes = kb.accessibility_nodes();
    let haptic_row = toggle_nodes
        .iter()
        .find(|n| n.label == "按键震动")
        .expect("haptic toggle")
        .clone();
    let cmds = tap_at(
        &mut kb,
        1,
        haptic_row.x + haptic_row.width * 0.5,
        haptic_row.y + haptic_row.height * 0.5,
        80,
    );
    assert_eq!(
        cmds,
        vec![ShellCommand::SetSetting {
            key: "haptic".to_owned(),
            value: "false".to_owned(),
        }]
    );
    assert!(!kb.quick_toggles().haptic);

    // 2) 打开定制工具栏面板：移除第一项并点「完成」保存，发出 SetSetting(toolbar=...)
    kb.set_panel(ActivePanel::toolbar(crate::ToolbarTool::DEFAULT.to_vec()));
    let _ = kb.render().expect("toolbar panel render");
    let done_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "完成")
        .expect("done node");
    // 先把一个工具移除再保存
    kb.set_toolbar_csv(Some("EMOJI,KEYBOARDS,EDIT"));
    assert_eq!(kb.toolbar_tools().len(), 3);
    kb.set_panel(ActivePanel::toolbar(vec![
        crate::ToolbarTool::Emoji,
        crate::ToolbarTool::Edit,
    ]));
    let save_cmds = tap_at(
        &mut kb,
        2,
        done_node.x + done_node.width * 0.5,
        done_node.y + done_node.height * 0.5,
        140,
    );
    assert_eq!(*kb.active_panel(), ActivePanel::None);
    assert_eq!(
        save_cmds,
        vec![ShellCommand::SetSetting {
            key: "toolbar".to_owned(),
            value: "EMOJI,EDIT".to_owned(),
        }]
    );
    assert_eq!(
        kb.toolbar_tools(),
        &[crate::ToolbarTool::Emoji, crate::ToolbarTool::Edit]
    );

    // 3) 进入键盘高度调节模式：拖拽调高，再点右侧「完成」胶囊退出
    kb.start_resize();
    assert!(kb.is_resizing());
    let resize_dirty = kb.render().expect("resize handle render");
    assert!(!resize_dirty.is_empty());
    let done = crate::panel::resize_done_rect(kb.layout());
    let drag_cmds = kb.on_resize_drag(21.6 * kb.layout().scale, true);
    assert_eq!(
        drag_cmds,
        vec![ShellCommand::SetHeightPercent {
            percent: 110,
            commit: true,
        }]
    );
    tap_at(
        &mut kb,
        3,
        done.0 + done.2 * 0.5,
        done.1 + done.3 * 0.5,
        260,
    );
    assert!(!kb.is_resizing());
}

#[test]
fn voice_panel_space_hold_drag_and_custom_theme_loading() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let mut cfg = kb.gesture_config();
    cfg.voice_hold_space = true;
    kb.set_gesture_config(cfg);

    // 1) 按住空格 410ms 触发 VoiceHoldStart
    let (sx, sy) = find_key_center(&kb, |a| matches!(a, KeyAction::Space));
    let down = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: sx,
        y: sy,
        time_ms: 100,
    });
    assert!(down.next_tick_ms.is_some());
    let tick = kb.on_tick(510);
    assert_eq!(tick.commands, vec![ShellCommand::VoiceHoldStart]);

    // 2) 宿主打开按住说话语音面板，开始收音前显示「准备中」，静音的第一帧也要重画
    kb.open_voice_panel(true, "发送");
    assert!(kb.set_voice_preparing());
    assert!(!kb.set_voice_preparing());
    let _ = kb.render().expect("preparing render");
    assert!(kb.push_voice_level(0.0));
    assert!(!kb.render().expect("ready render").is_empty());

    // 推音量并滑到右侧「发送」区松手
    assert!(kb.push_voice_level(0.75));
    let dirty = kb.render().expect("voice panel render");
    assert!(!dirty.is_empty());
    let nodes = kb.accessibility_nodes();
    let send_node = nodes
        .iter()
        .find(|n| n.label == "发送")
        .expect("send pad")
        .clone();
    let mv = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Move,
        x: send_node.x + send_node.width * 0.5,
        y: send_node.y + send_node.height * 0.5,
        time_ms: 560,
    });
    assert!(mv.haptic && mv.needs_render);
    let up = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: send_node.x + send_node.width * 0.5,
        y: send_node.y + send_node.height * 0.5,
        time_ms: 600,
    });
    assert_eq!(
        up.commands,
        vec![ShellCommand::VoiceFinish {
            act: true,
            hide: false,
        }]
    );

    // 3) 点按模式打开语音面板，点「撤回输入」发 VoiceCancel
    kb.open_voice_panel(false, "发送");
    let cancel_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "撤回输入")
        .expect("cancel pad");
    let cancel_cmds = tap_at(
        &mut kb,
        2,
        cancel_node.x + cancel_node.width * 0.5,
        cancel_node.y + cancel_node.height * 0.5,
        700,
    );
    assert_eq!(cancel_cmds, vec![ShellCommand::VoiceCancel]);
    kb.close_voice_panel();
    assert_eq!(*kb.active_panel(), ActivePanel::None);
}

#[test]
fn panel_repeat_and_haptic_hold_for_edit_catalog_and_space_cursor() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 1) 编辑板方向键长按连发：Down 立即发一次，400ms / 50ms tick 连发，Up 不重复发
    kb.set_panel(ActivePanel::edit());
    let _ = kb.render();
    let left_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label.contains("左"))
        .expect("编辑板应包含左方向键");
    let lx = left_node.x + left_node.width * 0.5;
    let ly = left_node.y + left_node.height * 0.5;
    let down = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: lx,
        y: ly,
        time_ms: 100,
    });
    assert_eq!(
        down.commands,
        vec![ShellCommand::Edit(crate::EditAction::Move {
            direction: crate::CursorDirection::Left,
            selecting: false,
        })]
    );
    assert!(down.next_tick_ms.is_some());
    let rep = kb.on_tick(510);
    assert_eq!(rep.commands.len(), 1);
    let up = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: lx,
        y: ly,
        time_ms: 530,
    });
    assert!(up.commands.is_empty(), "可连发键抬手不应重复触发");

    // 2) 符号面板删除键长按连发
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let _ = kb.render();
    let del_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "删除")
        .expect("符号面板应包含删除键");
    let dx = del_node.x + del_node.width * 0.5;
    let dy = del_node.y + del_node.height * 0.5;
    let del_down = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: dx,
        y: dy,
        time_ms: 1000,
    });
    assert_eq!(del_down.commands, vec![ShellCommand::DeleteBackward(1)]);
    let del_rep = kb.on_tick(1410);
    assert_eq!(del_rep.commands, vec![ShellCommand::DeleteBackward(1)]);
    let del_up = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Up,
        x: dx,
        y: dy,
        time_ms: 1450,
    });
    assert!(del_up.commands.is_empty());

    // 3) 关闭「长按空格说话」后长按空格 350ms：触发 haptic_hold 并直接进入光标拖动模式
    kb.close_panel();
    let mut cfg = kb.gesture_config();
    cfg.voice_hold_space = false;
    cfg.space_cursor = true;
    kb.set_gesture_config(cfg);
    let (sx, sy) = find_key_center(&kb, |a| matches!(a, KeyAction::Space));
    let sp_down = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Down,
        x: sx,
        y: sy,
        time_ms: 2000,
    });
    assert!(sp_down.next_tick_ms.is_some());
    let sp_hold = kb.on_tick(2360);
    assert!(sp_hold.haptic_hold, "长按空格进光标态应触发 haptic_hold");
    assert!(
        !sp_hold.commands.contains(&ShellCommand::VoiceHoldStart),
        "关闭长按空格说话时不应触发 VoiceHoldStart"
    );
    let drag = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Move,
        x: sx + 80.0,
        y: sy,
        time_ms: 2400,
    });
    assert!(
        drag.commands
            .iter()
            .any(|c| matches!(c, ShellCommand::MoveCursor(d) if *d > 0)),
        "进入光标态后横滑应移动光标: {:?}",
        drag.commands
    );
}

#[test]
fn thumb_side_three_state_cycle_and_panel_mirroring() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let w = kb.layout().width_px as f32;

    // 1) 功能面板「常用手」磁贴三态循环：None → Left → Right → None
    kb.set_panel(ActivePanel::functions(0));
    let _ = kb.render();
    let tile_std = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "常用手")
        .expect("默认应显示常用手磁贴");
    let tx = tile_std.x + tile_std.width * 0.5;
    let ty = tile_std.y + tile_std.height * 0.5;

    let to_left = tap_at(&mut kb, 1, tx, ty, 50);
    assert_eq!(kb.layout().thumb_side, crate::ThumbSide::Left);
    assert_eq!(
        to_left,
        vec![ShellCommand::SetSetting {
            key: "arrangement".to_owned(),
            value: "LEFT_THUMB".to_owned(),
        }]
    );
    assert!(
        kb.accessibility_nodes().iter().any(|n| n.label == "左手"),
        "切到左手后磁贴应显示「左手」"
    );

    let to_right = tap_at(&mut kb, 2, tx, ty, 120);
    assert_eq!(kb.layout().thumb_side, crate::ThumbSide::Right);
    assert_eq!(
        to_right,
        vec![ShellCommand::SetSetting {
            key: "arrangement".to_owned(),
            value: "RIGHT_THUMB".to_owned(),
        }]
    );
    assert!(
        kb.accessibility_nodes().iter().any(|n| n.label == "右手"),
        "切到右手后磁贴应显示「右手」"
    );

    // 2) 右手排布下：面板顶栏返回镜像到右上，点返回能关闭面板
    let back_right = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "返回")
        .expect("功能面板返回按钮");
    assert!(
        back_right.x > w * 0.5,
        "右手排布下功能面板返回键应在右上角: x={}, w={w}",
        back_right.x
    );
    let _ = tap_at(
        &mut kb,
        3,
        back_right.x + back_right.width * 0.5,
        back_right.y + back_right.height * 0.5,
        180,
    );
    assert_eq!(*kb.active_panel(), ActivePanel::None);

    // 3) 右手排布下：符号面板分类列与返回在右侧，删除/锁定操作列在左侧
    kb.set_panel(ActivePanel::catalog(CatalogKind::Symbols));
    let _ = kb.render();
    let sym_nodes = kb.accessibility_nodes();
    let sym_cat = sym_nodes
        .iter()
        .find(|n| n.role == crate::AccessibilityRole::SideItem)
        .expect("右手符号分类项");
    let sym_del = sym_nodes
        .iter()
        .find(|n| n.label == "删除")
        .expect("右手符号删除键");
    let sym_back = sym_nodes
        .iter()
        .find(|n| n.label == "返回")
        .expect("右手符号返回键");
    assert!(
        sym_cat.x > w * 0.5 && sym_back.x > w * 0.5,
        "右手排布下符号分类与返回应在右侧: cat.x={}, back.x={}, w={w}",
        sym_cat.x,
        sym_back.x
    );
    assert!(
        sym_del.x < w * 0.5,
        "右手排布下符号删除操作列应镜像到左侧: del.x={}, w={w}",
        sym_del.x
    );
    let _ = tap_at(
        &mut kb,
        4,
        sym_back.x + sym_back.width * 0.5,
        sym_back.y + sym_back.height * 0.5,
        240,
    );
    assert_eq!(*kb.active_panel(), ActivePanel::None);

    // 4) 左手排布下：候选展开网格侧栏（返回/删除/重输）与收起键镜像到左侧
    kb.set_thumb_side(crate::ThumbSide::Left);
    let (xn, yn) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let (xi, yi) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'i', .. }));
    tap_at(&mut kb, 5, xn, yn, 300);
    tap_at(&mut kb, 6, xi, yi, 340);
    kb.set_panel(ActivePanel::candidate_grid());
    let _ = kb.render();
    let left_grid_nodes = kb.accessibility_nodes();
    let grid_back = left_grid_nodes
        .iter()
        .find(|n| n.label == "返回")
        .expect("候选网格返回键");
    assert!(
        grid_back.x < w * 0.5,
        "左手排布下候选网格侧栏返回键应在左侧: x={}, w={w}",
        grid_back.x
    );

    // 5) 再切一次回到 None
    kb.set_thumb_side(crate::ThumbSide::Right);
    kb.set_panel(ActivePanel::functions(0));
    let _ = kb.render();
    let tile_right = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "右手")
        .expect("右手磁贴");
    let to_std = tap_at(
        &mut kb,
        7,
        tile_right.x + tile_right.width * 0.5,
        tile_right.y + tile_right.height * 0.5,
        420,
    );
    assert_eq!(kb.layout().thumb_side, crate::ThumbSide::None);
    assert_eq!(
        to_std,
        vec![ShellCommand::SetSetting {
            key: "arrangement".to_owned(),
            value: "STANDARD".to_owned(),
        }]
    );
}
