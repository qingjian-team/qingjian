//! 删除键拖删：步数记账、逐格放回与删整行。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::{KeyAction, ShellCommand, SurfaceMetrics};

use super::{find_key_center, sample_keyboard, tap_at};

#[test]
fn drag_ledger_and_delete_helpers() {
    use crate::gesture::DragLedger;
    use crate::keyboard::delete::{
        delete_step_by_char, deleted_step, line_delete_plan, press_deleted_tail,
    };

    // 1) DragLedger: 位移换算与采样密度无关，回滑到起点附近也能放回最后一步
    let step = 28.0_f32;
    assert_eq!(DragLedger::steps_of(0.0, step), 0);
    assert_eq!(DragLedger::steps_of(-28.0, step), -1);
    assert_eq!(DragLedger::steps_of(-84.0, step), -3);
    assert_eq!(DragLedger::steps_of(-55.0, step), -1);
    assert_eq!(DragLedger::steps_of(-56.1, step), -2);
    assert_eq!(DragLedger::steps_of(-100.0, 0.0), 0);

    let mut ledger = DragLedger::default();
    assert_eq!(ledger.delta(-1), 1);
    assert_eq!(ledger.delta(-2), 1);
    assert_eq!(ledger.delta(-1), -1);
    assert_eq!(ledger.delta(0), -1);
    assert_eq!(ledger.delta(0), 0);
    assert_eq!(ledger.delta(-1), 1);
    assert_eq!(ledger.delta(1), -2);
    assert_eq!(ledger.delta(0), 1);
    ledger.reset();
    assert_eq!(ledger.delta(-1), 1);

    // 2) deleted_step & press_deleted_tail
    assert_eq!(deleted_step("fou", Some('r')), "four");
    assert_eq!(deleted_step("ghi", Some(' ')), "ghi ");
    assert_eq!(deleted_step("fou", None), "fou");
    assert_eq!(
        press_deleted_tail(Some("nihao"), "niha").as_deref(),
        Some("o")
    );
    assert_eq!(press_deleted_tail(Some("nihao"), "nihao"), None);
    assert_eq!(press_deleted_tail(None, "nihao"), None);

    // 3) delete_step_by_char 仅汉字看中文开关，其余看英文开关
    assert!(delete_step_by_char('好', true, false));
    assert!(!delete_step_by_char('好', false, true));
    assert!(delete_step_by_char('a', false, true));
    assert!(!delete_step_by_char('a', true, false));

    // 4) line_delete_plan（含单字行不越行 & emoji UTF-16 安全）
    let p1 = line_delete_plan(Some("abc def\nline two"), "abc def\nline tw").unwrap();
    assert_eq!(p1.to_delete, "line tw");
    assert_eq!(p1.removed, "line two");
    assert_eq!(p1.remaining_after, "abc def\n");

    let p2 = line_delete_plan(Some("abc\na"), "abc\n").unwrap();
    assert_eq!(p2.to_delete, "");
    assert_eq!(p2.removed, "a");
    assert_eq!(p2.remaining_after, "abc\n");

    let p3 = line_delete_plan(None, "a\n😀").unwrap();
    assert_eq!(p3.to_delete, "😀");
    assert_eq!(p3.removed, "😀");
}

#[test]
fn backspace_delete_drag_restore_and_delete_line() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let mut cfg = kb.gesture_config();
    cfg.flick_delete_word = true;
    cfg.flick_delete_line = true;
    kb.set_gesture_config(cfg);

    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let step_px = 14.0 * kb.layout().scale;

    // 1) e06e162b 修复 #1：英文词后带空格 `abc def ghi ` 左拖再滑回起点，空格完整放回且无多余「撤销」
    let mut editor = "abc def ghi ".to_owned();
    let down = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 100,
    });
    assert!(down.commands.contains(&ShellCommand::PrepareBackspace));
    kb.set_before_backspace(&editor);
    editor.pop(); // 模拟宿主执行 DeleteBackward(1) 删掉末尾空格
    assert_eq!(editor, "abc def ghi");

    let move_left = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Move,
        x: bx - step_px * 1.2,
        y: by,
        time_ms: 140,
    });
    assert!(move_left.haptic_hold, "进入拖删应触发长按档震动");
    assert!(
        move_left
            .commands
            .contains(&ShellCommand::DeleteDragStep(1))
    );
    let to_del = kb.apply_delete_drag_step(&editor).expect("应删掉 ghi");
    assert_eq!(to_del, "ghi");
    editor.truncate(editor.len() - to_del.len());
    assert_eq!(editor, "abc def ");

    // 滑回起点附近（总位移不到一格）：把 `"ghi "` 完整放回
    let move_back = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Move,
        x: bx - step_px * 0.2,
        y: by,
        time_ms: 180,
    });
    assert_eq!(
        move_back.commands,
        vec![ShellCommand::CommitText("ghi ".to_owned())]
    );
    editor.push_str("ghi ");
    assert_eq!(editor, "abc def ghi ");

    let up = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: bx - step_px * 0.2,
        y: by,
        time_ms: 200,
    });
    assert_eq!(up.commands, vec![ShellCommand::EndDeleteDrag]);
    let undo_changed = kb.finish_delete_drag(&editor);
    assert!(!undo_changed, "全部放回原点后不得多出撤销");
    assert!(kb.session().candidates().is_empty());

    // 2) 左拖不放回松手：挂「撤销」，且后续 complete(editor) 不误清非空框上的「撤销」
    let mut editor2 = "hello world".to_owned();
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 300,
    });
    kb.set_before_backspace(&editor2);
    editor2.pop(); // 删 'd'
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Move,
        x: bx - step_px * 1.2,
        y: by,
        time_ms: 340,
    });
    let to_del2 = kb.apply_delete_drag_step(&editor2).unwrap();
    assert_eq!(to_del2, "worl");
    editor2.truncate(editor2.len() - to_del2.len());
    assert_eq!(editor2, "hello ");
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Up,
        x: bx - step_px * 1.2,
        y: by,
        time_ms: 360,
    });
    assert!(kb.finish_delete_drag(&editor2));
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("撤销")
    );
    assert!(!kb.complete(&editor2), "停在原处时 complete 不应清掉撤销");
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("撤销")
    );
    assert!(kb.complete("he"), "光标挪走后撤销应自动收起");
    assert!(kb.session().candidates().is_empty());

    // 3) 拼音组句左拖（中文逐字开 = 按音节删）与右滑放回：不越界删正文
    let mut cfg_zh = kb.gesture_config();
    cfg_zh.flick_delete_by_char_chinese = true;
    kb.set_gesture_config(cfg_zh);
    for (i, ch) in ['n', 'i', 'h', 'a', 'o'].into_iter().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: k, .. } if *k == ch),
        );
        let _ = tap_at(&mut kb, 10 + i as u64, x, y, 500 + i as u64 * 20);
    }
    assert!(kb.session().is_composing());
    let _ = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 700,
    });
    // 按下先删掉 'o' -> niha；拖 1 格按音节删掉 "ha"（合记 "hao"）；拖 2 格删掉 "ni"；拖 3 格停住不发 DeleteDragStep
    let drag_3 = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Move,
        x: bx - step_px * 3.2,
        y: by,
        time_ms: 740,
    });
    assert!(
        !drag_3
            .commands
            .iter()
            .any(|c| matches!(c, ShellCommand::DeleteDragStep(_))),
        "从组句起手的拖删绝不得越界删已上屏正文"
    );
    assert!(!kb.session().is_composing());

    // 滑回起点：放回 "ni" 与 "hao"，回到 "nihao" 组句
    let _ = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Move,
        x: bx - step_px * 0.1,
        y: by,
        time_ms: 780,
    });
    assert!(kb.session().is_composing());
    assert_eq!(kb.session().raw_before_cursor(), "nihao");
    let up_zh = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Up,
        x: bx - step_px * 0.1,
        y: by,
        time_ms: 800,
    });
    assert!(up_zh.commands.is_empty(), "组句内拖删不挂撤销");

    // 4) e06e162b 修复 #2：组句时下滑删整行，先补回按下删掉的字母再落定，撤销回来仍是完整 `two`
    kb.reset_session();
    kb.set_english_candidates(true);
    let _ = kb.choose_language(crate::InputLanguage::English);
    for (i, ch) in ['t', 'w', 'o'].into_iter().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: k, .. } if *k == ch),
        );
        let _ = tap_at(&mut kb, 30 + i as u64, x, y, 900 + i as u64 * 20);
    }
    assert_eq!(kb.session().raw_before_cursor(), "two");
    let _ = kb.on_touch(TouchEvent {
        id: 40,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 1000,
    });
    assert_eq!(kb.session().raw_before_cursor(), "tw");
    let _ = kb.on_touch(TouchEvent {
        id: 40,
        phase: TouchPhase::Move,
        x: bx,
        y: by + 24.0 * kb.layout().scale,
        time_ms: 1040,
    });
    let line_up = kb.on_touch(TouchEvent {
        id: 40,
        phase: TouchPhase::Up,
        x: bx,
        y: by + 24.0 * kb.layout().scale,
        time_ms: 1060,
    });
    assert_eq!(
        line_up.commands,
        vec![
            ShellCommand::CommitText("two".to_owned()),
            ShellCommand::DeleteLine,
        ],
        "下滑删整行前应先把按下删掉的 'o' 补回并落定为 two"
    );
    let del_line = kb.apply_delete_line("line two");
    assert_eq!(del_line, "line two");
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("撤销")
    );
}

/// 按音节拖删一路删过前面选好的词：选过的词撤回成拼音接着删，滑回起点时拼音一个不少。
#[test]
fn syllable_drag_through_held_words_restores_all_pinyin() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let mut cfg = kb.gesture_config();
    cfg.flick_delete_word = true;
    cfg.flick_delete_by_char_chinese = true;
    kb.set_gesture_config(cfg);
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let step_px = 14.0 * kb.layout().scale;

    for (i, ch) in "nihaoshijie".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: k, .. } if *k == ch),
        );
        let _ = tap_at(&mut kb, 10 + i as u64, x, y, 100 + i as u64 * 20);
    }
    for word in ["你", "好"] {
        let index = kb
            .session()
            .candidates()
            .iter()
            .position(|c| c.word == word)
            .expect("候选里有这个字");
        let _ = kb.session_mut().select_candidate(index);
    }
    assert_eq!(kb.session().held_text(), "你好");

    let touch = |kb: &mut crate::MobileKeyboard, phase, offset: f32, time_ms| {
        let _ = kb.on_touch(TouchEvent {
            id: 40,
            phase,
            x: bx + offset,
            y: by,
            time_ms,
        });
    };
    // 按下先撤回「好」，再左拖三格：删 jie、shi、hao，删空后「你」撤回成 ni
    touch(&mut kb, TouchPhase::Down, 0.0, 1000);
    assert_eq!(kb.session().held_text(), "你");
    touch(&mut kb, TouchPhase::Move, -step_px * 3.2, 1040);
    assert_eq!(kb.session().held_text(), "");
    assert_eq!(kb.session().raw_before_cursor(), "ni");
    touch(&mut kb, TouchPhase::Move, -step_px * 0.2, 1080);
    assert_eq!(kb.session().raw_before_cursor(), "nihaoshijie");
}
