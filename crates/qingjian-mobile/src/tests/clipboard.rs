//! 剪贴板、常用语与拆词面板。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::panel::ActivePanel;
use crate::panel::chrome::header_tab_rects;
use crate::{KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::{sample_keyboard, tap_at};

#[test]
fn selected_clipboard_tab_is_visible_on_light_background() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    for theme in ["system-blue", "wechat", "glass", "slate"] {
        kb.set_appearance(theme, false);
        for (i, tab) in header_tab_rects(kb.layout(), 2, false).iter().enumerate() {
            kb.set_panel(ActivePanel::clipboard(i == 1));
            kb.render().expect("clipboard render");
            let pixels = kb.pixels().expect("pixels");
            let width = kb.layout().width_px as usize;
            // 只看标题中间的字迹，避开底部的选中下划线。
            let mut rows = (tab.y + tab.h * 0.25) as usize..(tab.y + tab.h * 0.75) as usize;
            let visible = rows.any(|y| {
                (tab.x as usize..(tab.x + tab.w) as usize).any(|x| {
                    let at = (y * width + x) * 4;
                    pixels[at..at + 3].iter().all(|&c| c < 128)
                })
            });
            assert!(visible, "{theme} 浅色下第 {i} 个选中页签的标题不可见");
        }
    }
}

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

    // 1) 打开剪贴板面板并渲染，点击第一张卡片上屏并自动关闭面板（#1020）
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
    assert_eq!(
        *kb.active_panel(),
        ActivePanel::None,
        "点击剪贴板条目上屏后应自动关闭面板 (#1020)"
    );

    // 2) 重新打开剪贴板面板，对第一条卡片左滑过 35% 宽触发删除，发出 ClipboardChanged
    kb.set_panel(ActivePanel::clipboard(false));
    let _ = kb.render().expect("clipboard reopen render");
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

#[test]
fn panel_auto_close_for_clipboard_phrases_images_while_emoji_and_locked_symbols_stay_open() {
    let dir = std::env::temp_dir().join(format!(
        "qj-mobile-clip-autoclose-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let mut history = qingjian_learning::ClipboardHistory::open(&dir);
    history.add_image(&[0x89, 0x50, 0x4E, 0x47], "png").unwrap();
    drop(history);

    let mut store = qingjian_learning::PhraseBook::open(&dir);
    store.add("收到，马上处理", "", "").unwrap();
    drop(store);

    let data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/sample");
    let mut kb = MobileKeyboard::open(&data_dir, Some(&dir), SurfaceMetrics::default(), false)
        .expect("open mobile keyboard with user_dir");

    let strip_h = kb.layout().strip_height_px;
    let scale = kb.layout().scale;
    let first_card_y = strip_h + (22.0 + 4.0 + 20.0) * scale;

    // 1) 常用语面板点选条目上屏后自动关闭（#1020）
    kb.set_panel(ActivePanel::clipboard(true));
    let _ = kb.render().expect("phrases render");
    let phrase_cmds = tap_at(&mut kb, 1, 60.0 * scale, first_card_y, 10);
    assert_eq!(
        phrase_cmds,
        vec![ShellCommand::CommitText("收到，马上处理".to_owned())]
    );
    assert_eq!(
        *kb.active_panel(),
        ActivePanel::None,
        "点选常用语条目上屏后应自动关闭面板 (#1020)"
    );

    // 2) 剪贴板图片条目点击直接发送并自动关闭（#1020）
    kb.set_panel(ActivePanel::clipboard(false));
    let _ = kb.render().expect("clipboard image render");
    let img_cmds = tap_at(&mut kb, 2, 60.0 * scale, first_card_y + 24.0 * scale, 60);
    assert!(
        img_cmds
            .iter()
            .any(|c| matches!(c, ShellCommand::CommitImage(_))),
        "点击图片剪贴板条目应发出 CommitImage: {img_cmds:?}"
    );
    assert_eq!(
        *kb.active_panel(),
        ActivePanel::None,
        "点击图片剪贴板发送后应自动关闭面板 (#1020)"
    );

    // 3) 表情面板上屏后保持打开
    kb.set_panel(ActivePanel::catalog(crate::panel::CatalogKind::Emoji));
    let _ = kb.render().expect("emoji render");
    let grid_x = kb.layout().width_px as f32 * 0.3;
    let grid_y = strip_h + 70.0 * scale;
    let emoji_cmds = tap_at(&mut kb, 3, grid_x, grid_y, 120);
    assert!(
        emoji_cmds
            .iter()
            .any(|c| matches!(c, ShellCommand::CommitText(_))),
        "点击表情应上屏: {emoji_cmds:?}"
    );
    assert!(
        matches!(
            kb.active_panel(),
            ActivePanel::Catalog {
                kind: crate::panel::CatalogKind::Emoji,
                ..
            }
        ),
        "表情面板点选后应保持打开"
    );

    // 4) 符号面板未锁定时点选后自动关闭，锁定时保持打开
    kb.set_panel(ActivePanel::catalog(crate::panel::CatalogKind::Symbols));
    let _ = kb.render().expect("symbols render");
    let sym_cmds = tap_at(&mut kb, 4, grid_x, grid_y, 180);
    assert!(
        sym_cmds.iter().any(|c| matches!(
            c,
            ShellCommand::CommitText(_) | ShellCommand::CommitPair { .. }
        )),
        "点击符号应上屏: {sym_cmds:?}"
    );
    assert_eq!(
        *kb.active_panel(),
        ActivePanel::None,
        "符号面板未锁定时点选后应关闭"
    );

    kb.set_panel(ActivePanel::catalog(crate::panel::CatalogKind::Symbols));
    let _ = kb.render().expect("symbols render 2");
    let lock_btn = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label.contains("锁定"))
        .expect("lock button");
    let _ = tap_at(
        &mut kb,
        5,
        lock_btn.x + lock_btn.width * 0.5,
        lock_btn.y + lock_btn.height * 0.5,
        240,
    );
    let sym_cmds2 = tap_at(&mut kb, 6, grid_x, grid_y, 300);
    assert!(
        sym_cmds2.iter().any(|c| matches!(
            c,
            ShellCommand::CommitText(_) | ShellCommand::CommitPair { .. }
        )),
        "锁定后点击符号仍应上屏: {sym_cmds2:?}"
    );
    assert!(
        matches!(
            kb.active_panel(),
            ActivePanel::Catalog {
                kind: crate::panel::CatalogKind::Symbols,
                locked: true,
                ..
            }
        ),
        "符号面板锁定时点选后应保持打开"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
