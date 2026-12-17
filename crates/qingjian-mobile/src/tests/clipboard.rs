//! 剪贴板、常用语与拆词面板。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::panel::ActivePanel;
use crate::{KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::tap_at;

#[test]
fn clipboard_phrases_and_pieces_sweep_select_end_to_end() {
    let dir = std::env::temp_dir().join(format!("qj-mobile-clip-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut history = qingjian_learning::ClipboardHistory::open(&dir);
    history.add("今天天气真不错").unwrap();
    history.add("hello world").unwrap();
    drop(history);

    let data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/sample");
    let mut kb = MobileKeyboard::open(&data_dir, Some(&dir), SurfaceMetrics::default(), false)
        .expect("open mobile keyboard with user_dir");

    // 1) 打开剪贴板面板并渲染，点击第一张卡片上屏
    kb.set_panel(ActivePanel::clipboard(false));
    let dirty = kb.render().expect("clipboard render");
    assert!(!dirty.is_empty());

    let strip_h = kb.layout().strip_height_px;
    let scale = kb.layout().scale;
    let first_card_y = strip_h + (22.0 + 4.0 + 20.0) * scale;
    let commit = tap_at(&mut kb, 1, 60.0 * scale, first_card_y, 10);
    assert_eq!(
        commit,
        vec![ShellCommand::CommitText("hello world".to_owned())]
    );

    // 2) 对第一条卡片左滑过 35% 宽触发删除，发出 ClipboardChanged
    let w = kb.layout().width_px as f32;
    kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: w * 0.75,
        y: first_card_y,
        time_ms: 50,
    });
    let mv = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Move,
        x: w * 0.25,
        y: first_card_y,
        time_ms: 80,
    });
    assert!(mv.needs_render, "左滑过程应重画红底删除条");
    let up = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Up,
        x: w * 0.25,
        y: first_card_y,
        time_ms: 110,
    });
    assert!(
        up.commands.contains(&ShellCommand::ClipboardChanged),
        "左滑过阈值应删除并发出 ClipboardChanged: {:?}",
        up.commands
    );

    // 3) 拆词面板：点选全选 + 点「复制」发 CopyToClipboard
    kb.set_panel(ActivePanel::pieces(vec![
        "今天".to_owned(),
        "天气".to_owned(),
        "真好".to_owned(),
    ]));
    let pieces_dirty = kb.render().expect("pieces render");
    assert!(!pieces_dirty.is_empty());
    let nodes = kb.accessibility_nodes();
    let all_btn = nodes
        .iter()
        .find(|n| n.label == "全选")
        .expect("all btn")
        .clone();
    let copy_btn = nodes
        .iter()
        .find(|n| n.label == "复制")
        .expect("copy btn")
        .clone();
    tap_at(
        &mut kb,
        3,
        all_btn.x + all_btn.width * 0.5,
        all_btn.y + all_btn.height * 0.5,
        150,
    );
    let copy_cmds = tap_at(
        &mut kb,
        3,
        copy_btn.x + copy_btn.width * 0.5,
        copy_btn.y + copy_btn.height * 0.5,
        190,
    );
    assert_eq!(
        copy_cmds,
        vec![ShellCommand::CopyToClipboard("今天天气真好".to_owned())]
    );
    assert_eq!(*kb.active_panel(), ActivePanel::None);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clipboard_limit_truncates_and_multiline_expands_height() {
    let dir =
        std::env::temp_dir().join(format!("qj-mobile-clip-limit-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp clip dir");

    let mut history = qingjian_learning::ClipboardHistory::open(&dir);
    for i in 0..5 {
        let _ = history.add(&format!(
            "条目 {i}\n第二行内容\n第三行内容\n第四行展开才看得到\n第五行展开内容"
        ));
    }
    let limited = crate::panel::ClipboardData::load(Some(&dir), 3);
    assert_eq!(
        limited.clips.len(),
        3,
        "ClipboardData::load 应按 limit 裁切"
    );

    let layout = crate::layout::KeyboardLayout::build(
        KeyboardMode::Qwerty,
        SurfaceMetrics::default(),
        &crate::layout::LayoutSpec::default(),
    );
    let collapsed_max = crate::panel::clipboard_panel_max_scroll(&layout, &limited, 0, 0, None);
    let expanded_max = crate::panel::clipboard_panel_max_scroll(&layout, &limited, 0, 0, Some(0));
    assert!(
        expanded_max > collapsed_max,
        "多行剪贴板展开后卡片总高度应显著增加: collapsed={collapsed_max}, expanded={expanded_max}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
