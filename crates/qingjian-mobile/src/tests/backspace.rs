//! 删除键：长按连删、上划清空、空格移光标与按住锁定划键。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::{KeyAction, KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::{find_key_center, sample_keyboard, tap_at};

#[test]
fn backspace_long_press_repeat_via_tick() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));

    let down = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 1000,
    });
    assert_eq!(
        down.commands,
        vec![
            ShellCommand::PrepareBackspace,
            ShellCommand::DeleteBackward(1)
        ]
    );
    assert!(down.next_tick_ms.is_some());

    // 未到首次延迟前不触发
    let early = kb.on_tick(1200);
    assert!(early.commands.is_empty());

    // 超过 420ms 触发首次连删
    let fire1 = kb.on_tick(1450);
    assert_eq!(fire1.commands, vec![ShellCommand::DeleteBackward(1)]);

    // 抬手后停止连删
    kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Up,
        x: bx,
        y: by,
        time_ms: 1470,
    });
    let after_up = kb.on_tick(1600);
    assert!(after_up.commands.is_empty());
    assert!(after_up.next_tick_ms.is_none());
}

#[test]
fn space_cursor_drag_and_backspace_flick_clear() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let (sx, sy) = find_key_center(&kb, |a| matches!(a, KeyAction::Space));

    // 按住空格向右滑动超过 2 格（14pt * 3.0 = 42px/格）
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: sx,
        y: sy,
        time_ms: 10,
    });
    let mv = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Move,
        x: sx + 95.0,
        y: sy,
        time_ms: 40,
    });
    assert_eq!(mv.commands, vec![ShellCommand::MoveCursor(2)]);
    assert!(mv.haptic);

    // 抬手不应再输出空格
    let up = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: sx + 95.0,
        y: sy,
        time_ms: 70,
    });
    assert!(up.commands.is_empty());

    // 非组句态删除键上滑：取消长按连删并发出 ClearBeforeCursor
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 200,
    });
    let flick = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Move,
        x: bx,
        y: by - 70.0,
        time_ms: 240,
    });
    assert!(flick.next_tick_ms.is_none());
    let clear = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Up,
        x: bx,
        y: by - 75.0,
        time_ms: 270,
    });
    assert_eq!(clear.commands, vec![ShellCommand::ClearBeforeCursor]);
}

#[test]
fn backspace_hold_stops_at_empty_composition_and_locks_flick() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 先敲两个字母进入组句态
    let (nx, ny) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let (ix, iy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'i', .. }));
    tap_at(&mut kb, 1, nx, ny, 10);
    tap_at(&mut kb, 2, ix, iy, 30);
    assert!(kb.session().is_composing());

    // 按住退格键：Down 删掉第 1 个字母，400ms tick 删掉第 2 个字母，后续 tick 必须停在输入法内不得发出 DeleteBackward（issue #932）
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let down = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 100,
    });
    assert!(down.commands.is_empty());
    assert!(kb.session().is_composing());

    let tick1 = kb.on_tick(500);
    assert!(tick1.commands.is_empty());
    assert!(!kb.session().is_composing());

    // 组句已空后继续按着连发，绝不能误删输入框已有文字
    let tick2 = kb.on_tick(560);
    assert!(
        tick2.commands.is_empty(),
        "组句删空后的长按连发必须停在输入法内: {:?}",
        tick2.commands
    );

    // 连删启动后手指轻微上漂再抬手，不得误触发 ClearBeforeCursor
    let _ = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Move,
        x: bx,
        y: by - 80.0,
        time_ms: 580,
    });
    let up = kb.on_touch(TouchEvent {
        id: 10,
        phase: TouchPhase::Up,
        x: bx,
        y: by - 80.0,
        time_ms: 600,
    });
    assert!(
        !up.commands.contains(&ShellCommand::ClearBeforeCursor),
        "连删启动后上漂不得误清全文: {:?}",
        up.commands
    );

    // 抬手后新按一次退格：此时按下时不在组句态，应正常发出 DeleteBackward(1)
    let fresh = kb.on_touch(TouchEvent {
        id: 11,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 700,
    });
    assert_eq!(
        fresh.commands,
        vec![
            ShellCommand::PrepareBackspace,
            ShellCommand::DeleteBackward(1)
        ]
    );
}

#[test]
fn flick_clear_only_triggers_from_backspace_not_below_keys_and_tolerates_thumb_angle() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 1) 九宫格：按住「重输」上滑经过删除键，绝不能误触发删除键的「清空」
    kb.set_mode(KeyboardMode::NineKey);
    let (cx, cy) = find_key_center(&kb, |a| matches!(a, KeyAction::Clear));
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: cx,
        y: cy,
        time_ms: 100,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Move,
        x: bx,
        y: by,
        time_ms: 120,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Move,
        x: bx,
        y: by - 80.0,
        time_ms: 140,
    });
    let up_from_clear = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: bx,
        y: by - 80.0,
        time_ms: 160,
    });
    assert!(
        !up_from_clear
            .commands
            .contains(&ShellCommand::ClearBeforeCursor),
        "从九宫格「重输」上滑经过删除键不得触发清空: {:?}",
        up_from_clear.commands
    );

    // 2) 九宫格：直接按在删除键上，拇指先轻微偏左再斜上滑，必须顺利亮起「清空」并触发 ClearBeforeCursor
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 200,
    });
    // 模拟右边缘拇指刚起步时先偏左 35px、仅上移 8px（旧版此处会锁死 flick_broken）
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Move,
        x: bx - 35.0,
        y: by - 8.0,
        time_ms: 215,
    });
    // 继续向左上划过 18dp 阈值（scale=3.0 => 54px）
    let armed = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Move,
        x: bx - 50.0,
        y: by - 75.0,
        time_ms: 235,
    });
    assert!(armed.needs_render, "删除键斜上滑应亮起「清空」气泡");
    assert!(armed.next_tick_ms.is_none(), "亮起清空后应取消长按连删");
    // 滑回键面可取消清空，再上滑可重新触发
    let disarmed = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Move,
        x: bx,
        y: by - 5.0,
        time_ms: 250,
    });
    assert!(disarmed.needs_render, "滑回键面应取消「清空」气泡");
    let rearmed = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Move,
        x: bx - 30.0,
        y: by - 75.0,
        time_ms: 270,
    });
    assert!(rearmed.needs_render);
    let up_from_bs = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Up,
        x: bx - 30.0,
        y: by - 75.0,
        time_ms: 290,
    });
    assert_eq!(up_from_bs.commands, vec![ShellCommand::ClearBeforeCursor]);

    // 3) 26 键：按住「回车」上滑经过删除键，同样不得触发清空
    kb.set_mode(KeyboardMode::Qwerty);
    let (rx, ry) = find_key_center(&kb, |a| matches!(a, KeyAction::Return));
    let (qbx, qby) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let _ = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Down,
        x: rx,
        y: ry,
        time_ms: 400,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Move,
        x: qbx,
        y: qby,
        time_ms: 420,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Move,
        x: qbx,
        y: qby - 80.0,
        time_ms: 440,
    });
    let up_from_ret = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Up,
        x: qbx,
        y: qby - 80.0,
        time_ms: 460,
    });
    assert!(
        !up_from_ret
            .commands
            .contains(&ShellCommand::ClearBeforeCursor),
        "从 26 键「回车」上滑经过删除键不得触发清空: {:?}",
        up_from_ret.commands
    );
}

#[test]
fn backspace_while_follow_up_showing_dismisses_and_deletes_immediately() {
    let dict = qingjian_dictionary::Dictionary::parse("你\tni\t9000\n好\thao\t8500\n")
        .expect("valid sample dictionary");
    let engine = qingjian_core::Engine::new(dict)
        .with_learner(Box::new(qingjian_learning::FrequencyLearner::default()));
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("mobile keyboard init");
    let mut t = 100u64;
    let type_letters = |kb: &mut MobileKeyboard, s: &str, t: &mut u64| {
        for ch in s.chars() {
            let (x, y) = find_key_center(
                kb,
                |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
            );
            let _ = tap_at(kb, 1, x, y, *t);
            *t += 60;
        }
    };
    let commit_first = |kb: &mut MobileKeyboard, t: &mut u64| {
        let (sx, sy) = find_key_center(kb, |a| matches!(a, KeyAction::Space));
        let cmds = tap_at(kb, 1, sx, sy, *t);
        *t += 60;
        cmds
    };

    // 先建立「你 → 好」的个人二元转移，使上屏「你」后候选条出现上屏后联想「好」
    type_letters(&mut kb, "ni", &mut t);
    assert_eq!(
        commit_first(&mut kb, &mut t),
        vec![ShellCommand::CommitText("你".to_owned())]
    );
    type_letters(&mut kb, "hao", &mut t);
    assert_eq!(
        commit_first(&mut kb, &mut t),
        vec![ShellCommand::CommitText("好".to_owned())]
    );

    // 再打「你」并上屏，此时候选条应展示上屏后联想
    type_letters(&mut kb, "ni", &mut t);
    assert_eq!(
        commit_first(&mut kb, &mut t),
        vec![ShellCommand::CommitText("你".to_owned())]
    );
    assert!(
        kb.session().candidates().iter().any(|c| c.word == "好"),
        "上屏「你」后应出现联想候选「好」，实际: {:?}",
        kb.session().candidates()
    );

    // 第一次按退格：必须同时收起联想候选并立刻删掉刚上屏的字（issue #1344）
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let cmds = tap_at(&mut kb, 1, bx, by, t);
    assert!(
        cmds.contains(&ShellCommand::DeleteBackward(1)),
        "上屏后联想显示时首次退格应直接 DeleteBackward(1)，实际: {cmds:?}"
    );
    assert!(
        kb.session().candidates().is_empty(),
        "首次退格后上屏联想候选应收起"
    );
}

#[test]
fn backspace_with_completion_offers_only_dismisses_them() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    assert!(kb.complete("alice@"));
    assert!(!kb.session().candidates().is_empty());
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let cmds = tap_at(&mut kb, 1, bx, by, 100);
    assert!(
        !cmds.contains(&ShellCommand::DeleteBackward(1)),
        "补全显示时退格只收起补全，不删已上屏的字: {cmds:?}"
    );
    assert!(kb.session().candidates().is_empty());
}

#[test]
fn backspace_and_candidate_tap_emit_haptic_and_respect_toggle() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 1) 打拼音出候选后，点击候选条中的候选词应触发触觉反馈（#1054）
    for (idx, ch) in ['n', 'i'].into_iter().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 10 + idx as u64, x, y, 100 + idx as u64 * 40);
    }
    let cand = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.role == crate::AccessibilityRole::Candidate)
        .expect("组句后应存在候选节点");
    let cand_down = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Down,
        x: cand.x + cand.width * 0.5,
        y: cand.y + cand.height * 0.5,
        time_ms: 220,
    });
    assert!(cand_down.haptic, "点击候选词应触发震动反馈（#1054）");
    let _ = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Up,
        x: cand.x + cand.width * 0.5,
        y: cand.y + cand.height * 0.5,
        time_ms: 250,
    });

    // 2) 退格键点按与长按连删均应逐次触发震动反馈（#1375）
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let bs_down = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 300,
    });
    assert!(bs_down.haptic, "按下退格键应触发震动反馈（#1375）");
    let repeat_tick = kb.on_tick(760);
    assert!(
        repeat_tick.haptic,
        "长按退格连删每次应触发震动反馈（#1375）"
    );
    let _ = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Up,
        x: bx,
        y: by,
        time_ms: 780,
    });

    // 3) 关掉震动总开关后不再发出震动
    let mut toggles = kb.quick_toggles();
    toggles.haptic = false;
    kb.set_quick_toggles(toggles);
    let silent_bs = kb.on_touch(TouchEvent {
        id: 31,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 900,
    });
    assert!(!silent_bs.haptic, "关闭震动开关后退格不得触发震动");
    let _ = kb.on_touch(TouchEvent {
        id: 31,
        phase: TouchPhase::Up,
        x: bx,
        y: by,
        time_ms: 930,
    });
}
