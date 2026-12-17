//! 长按气泡、惯性滚动、剪贴板与拆词交互、无障碍节点。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::{KeyAction, KeyboardMode, MobileKeyboard, SurfaceMetrics};

use super::{sample_keyboard, tap_at};

#[test]
fn popup_fling_clipboard_pieces_and_a11y() {
    use crate::panel::{
        ActivePanel, ClipboardData, clipboard_accessibility_nodes, piece_display_label,
        visible_clipboard_images,
    };

    // 拆词空白标签区分制表符 ⇥、空格 ␣、数量与 \r 换行
    assert_eq!(piece_display_label("\n"), "↵");
    assert_eq!(piece_display_label("\r\n"), "↵");
    assert_eq!(piece_display_label("\r"), "↵");
    assert_eq!(piece_display_label(" "), "␣");
    assert_eq!(piece_display_label("   "), "␣3");
    assert_eq!(piece_display_label("\t"), "⇥");
    assert_eq!(piece_display_label("\t\t"), "⇥2");
    assert_eq!(piece_display_label("\t  "), "⇥ ␣2");
    assert_eq!(piece_display_label("hello"), "hello");

    let dir = std::env::temp_dir().join(format!(
        "qingjian-mobile-interaction-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(&dir);

    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 键面字号缩放（大字号渲染气泡、空格与九宫格侧栏不崩溃）
    kb.set_text_scales(1.0, 1.3);
    let _ = kb.set_mode(KeyboardMode::NineKey);
    let _ = kb.render().expect("nine key scaled render");
    let _ = kb.set_mode(KeyboardMode::Qwerty);
    let q_key = kb
        .layout()
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Letter { ch: 'q', .. }))
        .cloned()
        .expect("q key");
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: q_key.x + q_key.width * 0.5,
        y: q_key.y + q_key.height * 0.5,
        time_ms: 10,
    });
    let _ = kb.render().expect("bubble scaled render");
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Cancel,
        x: q_key.x + q_key.width * 0.5,
        y: q_key.y + q_key.height * 0.5,
        time_ms: 20,
    });

    // 功能面板记忆上次页签 & open_functions_panel 恢复
    kb.open_functions_panel(None);
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Functions { tab: 0 }
    ));
    let func_nodes = kb.accessibility_nodes();
    let settings_tab = func_nodes
        .iter()
        .find(|n| n.label == "键盘设置")
        .expect("settings tab");
    let _ = tap_at(
        &mut kb,
        2,
        settings_tab.x + settings_tab.width * 0.5,
        settings_tab.y + settings_tab.height * 0.5,
        50,
    );
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Functions { tab: 1 }
    ));
    kb.close_panel();
    kb.open_functions_panel(None);
    assert!(
        matches!(kb.active_panel(), ActivePanel::Functions { tab: 1 }),
        "重开功能面板应记住上次停留的「键盘设置」页签"
    );
    kb.open_functions_panel(Some(0));
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Functions { tab: 0 }
    ));
    kb.close_panel();

    // 原生越顶浮层模式下，顶排键按真实偏移置于键顶之上，候选条长按气泡越过画布顶边 y < 0 并导出 JSON
    kb.set_native_choice_popup(true);
    let _ = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Down,
        x: q_key.x + q_key.width * 0.5,
        y: q_key.y + q_key.height * 0.5,
        time_ms: 100,
    });
    let hold_q = kb.on_tick(500);
    assert!(hold_q.needs_render);
    let popup = kb.choice_popup().expect("top row native choice popup");
    let expected_q_y = q_key.y - popup.height - 3.0 * kb.layout().scale;
    assert!(
        (popup.y - expected_q_y).abs() < 1.0,
        "顶排键气泡应紧贴键顶之上: expected={expected_q_y}, actual={}",
        popup.y
    );
    let popup_json = kb.choice_popup_json().expect("choice popup json");
    assert!(popup_json.contains("\"items\"") && popup_json.contains("\"slots\""));
    let _ = kb
        .render()
        .expect("render with native choice popup skipped in canvas");
    // 纯垂直向下拖过 cancel_below_y（横向位移为 0）也应立即取消高亮
    let down_cancel = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Move,
        x: q_key.x + q_key.width * 0.5,
        y: q_key.y + q_key.height * 2.5,
        time_ms: 510,
    });
    assert!(down_cancel.needs_render);
    assert_eq!(
        kb.choice_popup().and_then(|p| p.highlighted),
        None,
        "横排选择气泡纯垂直下滑超过取消线应取消高亮"
    );
    let _ = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Cancel,
        x: q_key.x + q_key.width * 0.5,
        y: q_key.y + q_key.height * 0.5,
        time_ms: 520,
    });
    assert!(kb.choice_popup_json().is_none());

    // 先输入并选中一次「你好」使其可遗忘，再重打「nihao」长按首候选验证越顶 y < 0 与上滑进入负 y 区选「删除」
    let type_nihao = |kb: &mut MobileKeyboard, base_id: u64, base_t: u64| {
        for (idx, ch) in ['n', 'i', 'h', 'a', 'o'].into_iter().enumerate() {
            let key = kb
                .layout()
                .keys
                .iter()
                .find(|k| matches!(k.action, KeyAction::Letter { ch: c, .. } if c == ch))
                .cloned()
                .expect("letter key");
            let _ = tap_at(
                kb,
                base_id + idx as u64,
                key.x + key.width * 0.5,
                key.y + key.height * 0.5,
                base_t + idx as u64 * 20,
            );
        }
    };
    type_nihao(&mut kb, 12, 540);
    let _ = kb.render().expect("render first nihao");
    let first_cand_x = kb.layout().scale * 30.0;
    let strip_mid_y = kb.layout().strip_height_px * 0.65;
    let _ = tap_at(&mut kb, 19, first_cand_x, strip_mid_y, 700);
    type_nihao(&mut kb, 20, 760);
    let _ = kb.render().expect("render second nihao");
    let _ = kb.on_touch(TouchEvent {
        id: 28,
        phase: TouchPhase::Down,
        x: first_cand_x,
        y: strip_mid_y,
        time_ms: 900,
    });
    let hold_cand = kb.on_tick(1300);
    assert!(hold_cand.needs_render);
    let cand_popup = kb
        .choice_popup()
        .expect("candidate overflow choice popup")
        .clone();
    assert!(
        cand_popup.y < 0.0,
        "候选条长按气泡在原生越顶模式下应位于画布顶边之上 y < 0，实际 y={}",
        cand_popup.y
    );
    assert_eq!(cand_popup.highlighted, None, "仅含删除时初始不预选");
    // 向上滑入负 y 越顶气泡区应高亮「删除」
    let _ = kb.on_touch(TouchEvent {
        id: 28,
        phase: TouchPhase::Move,
        x: cand_popup.x + cand_popup.width * 0.5,
        y: -20.0,
        time_ms: 1330,
    });
    assert_eq!(
        kb.choice_popup().and_then(|p| p.highlighted),
        Some(0),
        "手指滑入 y < 0 越顶气泡区应高亮删除项"
    );
    // 滑回候选条内应取消选中
    let _ = kb.on_touch(TouchEvent {
        id: 28,
        phase: TouchPhase::Move,
        x: cand_popup.x + cand_popup.width * 0.5,
        y: strip_mid_y,
        time_ms: 1360,
    });
    assert_eq!(kb.choice_popup().and_then(|p| p.highlighted), None);
    let _ = kb.on_touch(TouchEvent {
        id: 28,
        phase: TouchPhase::Cancel,
        x: first_cand_x,
        y: strip_mid_y,
        time_ms: 1380,
    });

    // 验证候选展开网格逐项无障碍节点
    kb.set_panel(ActivePanel::candidate_grid());
    let _ = kb.render().expect("render candidate grid");
    let grid_nodes = kb.accessibility_nodes();
    assert!(
        grid_nodes
            .iter()
            .any(|n| n.role == crate::AccessibilityRole::Candidate),
        "候选展开网格应导出逐项候选词无障碍节点"
    );

    // 面板垂直惯性滚动（目录面板快速上滑松手后 on_tick 继续推进 scroll_y）
    kb.set_panel(ActivePanel::catalog(crate::panel::CatalogKind::Emoji));
    let _ = kb.render().expect("render emoji catalog");
    let body_x = kb.layout().width_px as f32 * 0.5;
    let body_y = kb.layout().height_px as f32 * 0.7;
    let _ = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Down,
        x: body_x,
        y: body_y,
        time_ms: 1000,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Move,
        x: body_x,
        y: body_y - 120.0,
        time_ms: 1030,
    });
    let up_fling = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Up,
        x: body_x,
        y: body_y - 180.0,
        time_ms: 1050,
    });
    let scroll_at_up = match kb.active_panel() {
        ActivePanel::Catalog { scroll_y, .. } => *scroll_y,
        _ => 0.0,
    };
    assert!(
        up_fling.next_tick_ms.is_some(),
        "快速拖动松手应预约惯性滚动 tick"
    );
    let tick_fling = kb.on_tick(1066);
    let scroll_after_tick = match kb.active_panel() {
        ActivePanel::Catalog { scroll_y, .. } => *scroll_y,
        _ => 0.0,
    };
    assert!(
        tick_fling.needs_render && scroll_after_tick > scroll_at_up,
        "惯性 tick 应继续推进 scroll_y: before={scroll_at_up}, after={scroll_after_tick}"
    );

    // 工具栏定制面板 & 拆词面板逐项无障碍节点
    kb.set_panel(ActivePanel::toolbar(vec![crate::panel::ToolbarTool::Emoji]));
    let _ = kb.render().expect("render toolbar panel");
    let tb_nodes = kb.accessibility_nodes();
    assert!(
        tb_nodes.iter().any(|n| n.label.starts_with("移除")),
        "定制工具栏面板应导出已选工具项无障碍节点"
    );
    assert!(
        tb_nodes.iter().any(|n| n.label == "语音"),
        "定制工具栏面板应导出全部工具项无障碍节点"
    );

    kb.set_panel(ActivePanel::pieces(vec![
        "你好".to_owned(),
        "   ".to_owned(),
        "\t".to_owned(),
        "世界".to_owned(),
    ]));
    let _ = kb.render().expect("render pieces panel");
    let pieces_nodes = kb.accessibility_nodes();
    assert!(pieces_nodes.iter().any(|n| n.label == "你好"));
    assert!(pieces_nodes.iter().any(|n| n.label == "␣3"));
    assert!(pieces_nodes.iter().any(|n| n.label == "⇥"));

    // 剪贴板图片 96dp 槽位与卡片逐项无障碍节点
    let mut history = qingjian_learning::ClipboardHistory::open(&dir);
    let _ = history.add("普通剪贴板文本");
    let _ = history.add_image(&[0x89, 0x50, 0x4E, 0x47], "png");
    let clip_data = ClipboardData::load(Some(&dir), 100);
    let imgs = visible_clipboard_images(kb.layout(), &clip_data, None, 0.0, None, 0.0);
    assert_eq!(imgs.len(), 1);
    let expected_h = 96.0 * kb.layout().scale;
    assert!(
        (imgs[0].4 - expected_h).abs() < 1.0,
        "图片槽位高度应为 96pt * scale ({expected_h})，实际 {}",
        imgs[0].4
    );
    let mut surface = crate::surface::KeyboardSurface::new().expect("surface");
    let palette = crate::MobilePalette::from_theme_id("qingjian", false);
    let clip_nodes = clipboard_accessibility_nodes(
        kb.layout(),
        &clip_data,
        0,
        0,
        0.0,
        Some(0),
        0.0,
        surface.painter_mut(),
        &palette,
    );
    assert!(clip_nodes.iter().any(|n| n.label == "图片"));
    assert!(clip_nodes.iter().any(|n| n.label == "收起"));
    assert!(clip_nodes.iter().any(|n| n.label == "展开"));
    assert!(
        clip_nodes
            .iter()
            .any(|n| n.label.contains("普通剪贴板文本"))
    );
    assert!(clip_nodes.iter().any(|n| n.label == "保存相册"));

    let _ = std::fs::remove_dir_all(&dir);
}
