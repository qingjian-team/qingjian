//! 候选条、展开网格、符号面板、拆词、剪贴板与编辑板的交互细节。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::panel::ActivePanel;
use crate::{KeyAction, KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::{SAMPLE_DICT, find_key_center, sample_keyboard, tap_at};

#[test]
fn strip_grid_catalog_pieces_clipboard_and_edit() {
    let dir = std::env::temp_dir().join(format!("qj-mobile-strip-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");

    let data_dir = dir.join("data");
    let user_dir = dir.join("user");
    std::fs::create_dir_all(&data_dir).expect("create data dir");
    std::fs::create_dir_all(&user_dir).expect("create user dir");
    std::fs::write(data_dir.join("dict.tsv"), SAMPLE_DICT).expect("write dict.tsv");

    let mut history = qingjian_learning::ClipboardHistory::open(&user_dir);
    let _ = history.add("你好世界");
    let mut book = qingjian_learning::PhraseBook::open(&user_dir);
    let _ = book.add("第一条常用语", "工作", "gz");

    let mut kb = MobileKeyboard::open(&data_dir, Some(&user_dir), SurfaceMetrics::default(), false)
        .expect("create keyboard");

    // 候选网格点「全部」不反切，点「单字」切到单字，再点「单字」保持单字
    let (nx, ny) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let (ix, iy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'i', .. }));
    let (hx, hy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'h', .. }));
    let (ax, ay) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'a', .. }));
    let (ox, oy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'o', .. }));
    for (idx, (x, y)) in [(nx, ny), (ix, iy), (hx, hy), (ax, ay), (ox, oy)]
        .into_iter()
        .enumerate()
    {
        let _ = tap_at(&mut kb, 1 + idx as u64, x, y, 100 + idx as u64 * 30);
    }
    assert!(kb.session().preedit_cursor() > 0);
    // 拼音行按住拖动挪动光标
    let preedit_y = kb.layout().strip_height_px * 0.16;
    let _ = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Down,
        x: 60.0,
        y: preedit_y,
        time_ms: 300,
    });
    let drag_caret = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Move,
        x: 24.0,
        y: preedit_y,
        time_ms: 330,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Up,
        x: 24.0,
        y: preedit_y,
        time_ms: 360,
    });
    assert!(
        drag_caret.needs_render,
        "拼音行水平拖动应触发重绘并挪动光标"
    );
    assert!(
        kb.session().preedit_cursor() < kb.session().preedit().chars().count(),
        "拖动后 preedit_cursor 应落在中间位置"
    );

    kb.set_panel(ActivePanel::candidate_grid());
    let _ = kb.render();
    let grid_nodes = kb.accessibility_nodes();
    let all_node = grid_nodes
        .iter()
        .find(|n| n.label == "全部")
        .expect("all tab");
    let single_node = grid_nodes
        .iter()
        .find(|n| n.label == "单字")
        .expect("single tab");
    assert!(!kb.session().single_chars());
    let _ = tap_at(
        &mut kb,
        11,
        all_node.x + all_node.width * 0.5,
        all_node.y + all_node.height * 0.5,
        400,
    );
    assert!(
        !kb.session().single_chars(),
        "点已激活的「全部」不应反切到单字"
    );
    let _ = tap_at(
        &mut kb,
        12,
        single_node.x + single_node.width * 0.5,
        single_node.y + single_node.height * 0.5,
        450,
    );
    assert!(kb.session().single_chars(), "点「单字」应切到单字模式");
    let _ = tap_at(
        &mut kb,
        13,
        single_node.x + single_node.width * 0.5,
        single_node.y + single_node.height * 0.5,
        500,
    );
    assert!(
        kb.session().single_chars(),
        "再点已激活的「单字」不应反切回全部"
    );
    kb.close_panel();
    kb.reset_session();

    // 符号面板横滑切分类 + 记忆上次分类与锁定态 + 按住放大气泡
    let (sym_x, sym_y) = find_key_center(&kb, |a| matches!(a, KeyAction::OpenSymbolsPanel));
    let _ = tap_at(&mut kb, 19, sym_x, sym_y, 550);
    let _ = kb.render();
    let grid_x = kb.layout().width_px as f32 * 0.4;
    let grid_y = kb.layout().height_px as f32 * 0.4;
    let down_cat = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Down,
        x: grid_x,
        y: grid_y,
        time_ms: 600,
    });
    assert!(down_cat.needs_render);
    assert!(
        matches!(
            kb.active_panel(),
            ActivePanel::Catalog {
                pressed_cell: Some(_),
                ..
            }
        ),
        "按下目录格子应展示放大预览气泡"
    );
    let _ = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Move,
        x: grid_x - kb.layout().width_px as f32 * 0.35,
        y: grid_y,
        time_ms: 640,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Up,
        x: grid_x - kb.layout().width_px as f32 * 0.35,
        y: grid_y,
        time_ms: 680,
    });
    let cat_after_swipe = match kb.active_panel() {
        ActivePanel::Catalog { category_idx, .. } => *category_idx,
        other => panic!("expected Catalog, got {other:?}"),
    };
    assert_eq!(cat_after_swipe, 1, "左滑网格应切到下一分类");
    kb.close_panel();
    let _ = tap_at(&mut kb, 21, sym_x, sym_y, 720);
    assert!(
        matches!(
            kb.active_panel(),
            ActivePanel::Catalog {
                category_idx: 1,
                ..
            }
        ),
        "重开符号面板应记住上次分类下标"
    );
    kb.close_panel();

    // 拆词面板实时 composing 预览 + 返回确认上屏 + 长按连选
    kb.set_panel(ActivePanel::pieces(vec![
        "你好".to_owned(),
        "世界".to_owned(),
    ]));
    let _ = kb.render();
    let chip_x = 40.0;
    let chip_y = kb.layout().strip_height_px + 28.0 * kb.layout().scale;
    let _ = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Down,
        x: chip_x,
        y: chip_y,
        time_ms: 800,
    });
    let hold_tick = kb.on_tick(1160);
    assert!(hold_tick.haptic_hold, "拆词面板长按应进入连选并轻震");
    assert_eq!(
        kb.preedit(),
        "你好",
        "选中拆词块后应实时反映在 preedit 预览中"
    );
    let _ = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Up,
        x: chip_x,
        y: chip_y,
        time_ms: 1200,
    });
    let back_x = 24.0 * kb.layout().scale;
    let back_y = kb.layout().strip_height_px * 0.5;
    let back_cmds = tap_at(&mut kb, 31, back_x, back_y, 1240);
    assert_eq!(
        back_cmds,
        vec![ShellCommand::CommitText("你好".to_owned())],
        "拆词点返回应确认上屏已选文字并回到剪贴板"
    );
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Clipboard { tab: 0, .. }
    ));

    // 剪贴板非空点清空进入 armed，点空白取消；空列表点清空不进入 armed
    let clear_x = kb.layout().width_px as f32 - 20.0 * kb.layout().scale;
    let clear_y = kb.layout().strip_height_px * 0.5;
    let _ = tap_at(&mut kb, 32, clear_x, clear_y, 1300);
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Clipboard {
            clear_armed: true,
            ..
        }
    ));
    let blank_x = kb.layout().width_px as f32 * 0.5;
    let blank_y = kb.layout().height_px as f32 - 12.0 * kb.layout().scale;
    let _ = tap_at(&mut kb, 33, blank_x, blank_y, 1340);
    assert!(
        matches!(
            kb.active_panel(),
            ActivePanel::Clipboard {
                clear_armed: false,
                ..
            }
        ),
        "点剪贴板其他区域应取消二次清空确认态"
    );

    // 编辑板按压高亮 + 选区态按删除自动退出 selecting
    kb.set_panel(ActivePanel::edit());
    let _ = kb.render();
    let edit_nodes = kb.accessibility_nodes();
    let sel_node = edit_nodes
        .iter()
        .find(|n| n.label == "开始选择")
        .expect("select button");
    let del_node = edit_nodes
        .iter()
        .find(|n| n.label == "删除")
        .expect("delete button");
    let down_sel = kb.on_touch(TouchEvent {
        id: 40,
        phase: TouchPhase::Down,
        x: sel_node.x + sel_node.width * 0.5,
        y: sel_node.y + sel_node.height * 0.5,
        time_ms: 1400,
    });
    assert!(down_sel.needs_render);
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Edit {
            pressed: Some(crate::panel::EditTile::Select),
            ..
        }
    ));
    let _ = kb.on_touch(TouchEvent {
        id: 40,
        phase: TouchPhase::Up,
        x: sel_node.x + sel_node.width * 0.5,
        y: sel_node.y + sel_node.height * 0.5,
        time_ms: 1440,
    });
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Edit {
            selecting: true,
            pressed: None,
        }
    ));
    let _ = tap_at(
        &mut kb,
        41,
        del_node.x + del_node.width * 0.5,
        del_node.y + del_node.height * 0.5,
        1480,
    );
    assert!(
        matches!(
            kb.active_panel(),
            ActivePanel::Edit {
                selecting: false,
                pressed: None,
            }
        ),
        "编辑板删除键应自动退出选区态"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nine_key_backspace_all_keeps_chinese_period() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    kb.set_mode(KeyboardMode::NineKey);

    let (d6x, d6y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('6')));
    let (d4x, d4y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('4')));
    let (bsx, bsy) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));

    let _ = tap_at(&mut kb, 1, d6x, d6y, 10);
    let _ = tap_at(&mut kb, 2, d4x, d4y, 40);
    assert!(kb.session().is_composing());

    let _ = tap_at(&mut kb, 3, bsx, bsy, 80);
    let _ = tap_at(&mut kb, 4, bsx, bsy, 120);
    assert!(!kb.session().is_composing());

    // 九宫格默认左侧栏第 2 格是句号 `.`：删空拼音后仍应输出中文全角句号「。」（#1367）
    let (side_x, side_y, side_w, side_h) = kb.layout().side_bounds.expect("nine key side bounds");
    let cmds = tap_at(
        &mut kb,
        5,
        side_x + side_w * 0.5,
        side_y + side_h * 0.35,
        160,
    );
    assert_eq!(cmds, vec![ShellCommand::CommitText("。".to_owned())]);
}

#[test]
fn non_composing_strip_right_button_closes_candidates() {
    let dict = qingjian_dictionary::Dictionary::parse(SAMPLE_DICT).expect("valid sample dict");
    let engine = qingjian_core::Engine::new(dict)
        .with_learner(Box::new(qingjian_learning::FrequencyLearner::default()));
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("mobile keyboard init");
    let (ex, ey, ew, eh) = crate::panel::expand_button_rect(kb.layout());
    let rx = ex + ew * 0.5;
    let ry = ey + eh * 0.5;

    // 1) 上屏后联想：先连续输入「你好」「世界」学出接续，再打「你好」上屏触发上屏后联想
    let type_word = |kb: &mut MobileKeyboard, pinyin: &str, base_ms: u64| {
        for (i, ch) in pinyin.chars().enumerate() {
            let (x, y) = find_key_center(
                kb,
                |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
            );
            let _ = tap_at(kb, 1, x, y, base_ms + i as u64 * 20);
        }
        let (sx, sy) = find_key_center(kb, |a| matches!(a, KeyAction::Space));
        let _ = tap_at(kb, 2, sx, sy, base_ms + 160);
    };
    type_word(&mut kb, "nihao", 10);
    type_word(&mut kb, "shijie", 250);
    type_word(&mut kb, "nihao", 500);
    assert!(!kb.session().is_composing());
    assert!(
        !kb.session().candidates().is_empty(),
        "上屏「你好」后应出现联想候选"
    );
    let _ = kb.render().expect("follow-up strip render");
    assert!(
        kb.accessibility_nodes()
            .iter()
            .any(|n| n.label == "关闭候选"),
        "联想态右端按钮无障碍标签应为「关闭候选」"
    );
    let cmds = tap_at(&mut kb, 1, rx, ry, 800);
    assert!(cmds.is_empty(), "键盘不收：{cmds:?}");
    assert!(kb.session().candidates().is_empty());
    assert_eq!(*kb.active_panel(), ActivePanel::None);

    // 关掉后是工具栏，同一位置再点一下才收起键盘
    let _ = kb.render().expect("toolbar render");
    let again = tap_at(&mut kb, 1, rx, ry, 830);
    assert_eq!(again, vec![ShellCommand::HideKeyboard]);

    // 2) 清空后的「撤销」同样是「关闭候选」
    kb.session_mut().offer_undo_clear("已清空内容");
    assert!(!kb.session().is_composing());
    let _ = kb.render().expect("undo strip render");
    let undo_cmds = tap_at(&mut kb, 2, rx, ry, 860);
    assert!(undo_cmds.is_empty(), "键盘不收：{undo_cmds:?}");
    assert!(kb.session().candidates().is_empty());
    assert_eq!(*kb.active_panel(), ActivePanel::None);

    // 3) 邮箱补全同样是「关闭候选」
    assert!(kb.complete("user@"));
    assert!(!kb.session().is_composing());
    assert!(!kb.session().candidates().is_empty());
    let _ = kb.render().expect("completion strip render");
    let comp_cmds = tap_at(&mut kb, 3, rx, ry, 920);
    assert!(comp_cmds.is_empty(), "键盘不收：{comp_cmds:?}");
    assert!(kb.session().candidates().is_empty());
    assert_eq!(*kb.active_panel(), ActivePanel::None);

    // 4) 组句态恢复为「展开候选」并打开候选网格
    for (i, ch) in "nihao".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 4, x, y, 980 + i as u64 * 30);
    }
    assert!(kb.session().is_composing());
    let _ = kb.render().expect("composing strip render");
    assert!(
        kb.accessibility_nodes()
            .iter()
            .any(|n| n.label == "展开候选"),
        "组句态右端按钮无障碍标签应保持「展开候选」"
    );
    let expand_cmds = tap_at(&mut kb, 5, rx, ry, 1200);
    assert!(expand_cmds.is_empty());
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::CandidateGrid { .. }
    ));
}

/// 墨岩浅色的高亮底是深色：九宫格键按下时，主字母与数字角标都要是浅色（#1222）。
#[test]
fn pressed_nine_key_has_no_dark_text_on_dark_highlight() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    kb.set_appearance("slate", false);
    kb.set_mode(KeyboardMode::NineKey);
    let key = kb
        .layout()
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::NineKeyDigit('6')))
        .expect("digit 6")
        .clone();
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: key.x + key.width * 0.5,
        y: key.y + key.height * 0.5,
        time_ms: 10,
    });
    let _ = kb.render().expect("pressed render");
    let bg = crate::theme::MobilePalette::from_theme_id("slate", false).pressed;
    let sum = |r: u8, g: u8, b: u8| i32::from(r) + i32::from(g) + i32::from(b);
    let (w, _) = kb.size();
    let pixels = kb.pixels().expect("pixels");
    let mut light_rows = std::collections::BTreeSet::new();
    for y in (key.y + 4.0) as usize..(key.y + key.height - 4.0) as usize {
        for x in (key.x + 4.0) as usize..(key.x + key.width - 4.0) as usize {
            let at = (y * w as usize + x) * 4;
            let delta = sum(pixels[at], pixels[at + 1], pixels[at + 2]) - sum(bg.r, bg.g, bg.b);
            assert!(delta > -12, "({x}, {y}) 比高亮底还暗");
            if delta > 150 {
                light_rows.insert(y);
            }
        }
    }
    let upper = key.y + key.height * 0.36;
    assert!(light_rows.iter().any(|y| (*y as f32) < upper), "角标看不见");
    assert!(
        light_rows.iter().any(|y| (*y as f32) > upper),
        "主字母看不见"
    );
}
