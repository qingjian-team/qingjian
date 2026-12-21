//! 打字：全键盘、九宫格、多指连打、上滑角标、滑行输入与长按选择气泡。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::{GestureConfig, KeyAction, KeyboardMode, ShellCommand, SurfaceMetrics};

use super::{find_key_center, sample_keyboard, tap_at};

#[test]
fn qwerty_typing_candidates_and_commit() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let mut time = 100;
    for ch in ['n', 'i', 'h', 'a', 'o'] {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let cmds = tap_at(&mut kb, 1, x, y, time);
        assert!(cmds.is_empty());
        time += 50;
    }

    assert!(!kb.session().preedit().is_empty());
    assert!(
        kb.session().candidates().iter().any(|c| c.word == "你好"),
        "候选应包含「你好」，实际为 {:?}",
        kb.session().candidates()
    );

    let (sx, sy) = find_key_center(&kb, |a| matches!(a, KeyAction::Space));
    let cmds = tap_at(&mut kb, 1, sx, sy, time);
    assert_eq!(cmds, vec![ShellCommand::CommitText("你好".to_owned())]);
    assert!(kb.session().preedit().is_empty());
}

#[test]
fn multitouch_rollover_preserves_order() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let (nx, ny) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let (ix, iy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'i', .. }));

    // 手指 1 按下 n 未抬起，手指 2 紧接着按下 i：应提前提交 n，最终组成 ni
    let r1 = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: nx,
        y: ny,
        time_ms: 10,
    });
    assert!(r1.haptic);
    assert!(kb.session().preedit().is_empty());

    let r2 = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: ix,
        y: iy,
        time_ms: 25,
    });
    assert!(r2.haptic);
    assert_eq!(kb.session().preedit(), "n");

    kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: nx,
        y: ny,
        time_ms: 40,
    });
    kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Up,
        x: ix,
        y: iy,
        time_ms: 55,
    });
    assert!(
        kb.session().candidates().iter().any(|c| c.word == "你"),
        "双指重叠应稳定输出 ni → 「你」，实际 preedit={:?}",
        kb.session().preedit()
    );
}

#[test]
fn flick_up_emits_corner_hint() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let (qx, qy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'q', .. }));
    let scale = kb.layout().scale;

    kb.on_touch(TouchEvent {
        id: 7,
        phase: TouchPhase::Down,
        x: qx,
        y: qy,
        time_ms: 100,
    });
    let moved = kb.on_touch(TouchEvent {
        id: 7,
        phase: TouchPhase::Move,
        x: qx,
        y: qy - 36.0 * scale,
        time_ms: 120,
    });
    assert!(moved.needs_render);
    let up = kb.on_touch(TouchEvent {
        id: 7,
        phase: TouchPhase::Up,
        x: qx,
        y: qy - 36.0 * scale,
        time_ms: 140,
    });
    assert_eq!(up.commands, vec![ShellCommand::CommitText("1".to_owned())]);
}

#[test]
fn nine_key_typing_produces_candidates_and_pinyin_choices() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    kb.set_mode(KeyboardMode::NineKey);
    assert_eq!(kb.mode(), KeyboardMode::NineKey);
    assert!(kb.layout().side_bounds.is_some());

    // 6 (MNO) + 4 (GHI) -> ni -> 你
    let (x6, y6) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('6')));
    let (x4, y4) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('4')));
    tap_at(&mut kb, 1, x6, y6, 100);
    tap_at(&mut kb, 1, x4, y4, 160);

    assert!(
        kb.session().candidates().iter().any(|c| c.word == "你"),
        "九宫格 64 应出现「你」，实际候选 {:?}",
        kb.session().candidates()
    );
    assert!(!kb.session().pinyin_choices().is_empty());
}

#[test]
fn swipe_input_renders_dirty_trail_and_decodes_chinese() {
    let mut kb = sample_keyboard(SurfaceMetrics {
        width_pt: 390.0,
        height_pt: 268.0,
        scale: 2.0,
        ..SurfaceMetrics::default()
    });
    kb.set_gesture_config(GestureConfig {
        swipe_input: true,
        ..GestureConfig::default()
    });
    let _ = kb.render().expect("cold render");

    let pts: Vec<(f32, f32)> = ['n', 'i', 'h', 'a', 'o']
        .into_iter()
        .map(|ch| {
            find_key_center(
                &kb,
                |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
            )
        })
        .collect();

    let _ = kb.on_touch(TouchEvent {
        id: 9,
        phase: TouchPhase::Down,
        x: pts[0].0,
        y: pts[0].1,
        time_ms: 100,
    });
    let mut saw_trail_dirty = false;
    for (idx, &(x, y)) in pts[1..].iter().enumerate() {
        let out = kb.on_touch(TouchEvent {
            id: 9,
            phase: TouchPhase::Move,
            x,
            y,
            time_ms: 130 + idx as u64 * 25,
        });
        if out.needs_render {
            let dirty = kb.render().expect("swipe move render");
            if !dirty.is_empty() {
                saw_trail_dirty = true;
            }
        }
    }
    assert!(saw_trail_dirty, "滑行过程应产出轨迹脏矩形");

    let last = *pts.last().expect("last point");
    let _ = kb.on_touch(TouchEvent {
        id: 9,
        phase: TouchPhase::Up,
        x: last.0,
        y: last.1,
        time_ms: 280,
    });
    let clear_dirty = kb.render().expect("swipe end render");
    assert!(!clear_dirty.is_empty(), "抬手应清除轨迹并刷新候选条");
    assert!(
        kb.session().candidates().iter().any(|c| c.word == "你好"),
        "滑行 nihao 应解出「你好」: {:?}",
        kb.session().candidates()
    );
}

#[test]
fn long_press_choice_popup_nine_key_letter_and_vertical_language() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let _ = kb.render().expect("initial render");

    // 1) 九宫格数字键 '2' 长按 360ms 弹出气泡，不滑抬手直接输出数字 "2"（不重复触发九宫格拼音）
    kb.set_mode(KeyboardMode::NineKey);
    let _ = kb.render().expect("nine key render");
    let (x2, y2) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('2')));
    let down = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: x2,
        y: y2,
        time_ms: 100,
    });
    assert!(
        down.next_tick_ms.is_some(),
        "支持长按的键应安排 350ms 定时器"
    );
    let tick = kb.on_tick(460);
    assert!(tick.haptic && tick.needs_render);
    let popup = kb.choice_popup().expect("nine key choice popup");
    assert!(!popup.vertical);
    assert_eq!(popup.items[popup.highlighted.unwrap()].title, "2");
    let dirty_show = kb.render().expect("render choice popup");
    assert!(!dirty_show.is_empty());

    let up = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: x2,
        y: y2,
        time_ms: 520,
    });
    assert_eq!(up.commands, vec![ShellCommand::CommitText("2".to_owned())]);
    assert!(kb.choice_popup().is_none());
    assert!(
        !kb.session().is_composing(),
        "长按气泡提交后不应重复触发九宫格按键"
    );
    let dirty_clear = kb.render().expect("clear choice popup");
    assert!(!dirty_clear.is_empty());

    // 2) 全键盘字母键长按（开启 long_press_upper 后默认选中大写 "Q"）
    kb.set_mode(KeyboardMode::Qwerty);
    let mut cfg = kb.gesture_config();
    cfg.long_press_upper = true;
    kb.set_gesture_config(cfg);
    let (xq, yq) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'q', .. }));
    kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: xq,
        y: yq,
        time_ms: 600,
    });
    let _ = kb.on_tick(960);
    assert_eq!(
        kb.choice_popup()
            .and_then(|p| p.highlighted.map(|i| p.items[i].title.as_str())),
        Some("Q")
    );
    let up_q = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Up,
        x: xq,
        y: yq,
        time_ms: 1000,
    });
    assert_eq!(
        up_q.commands,
        vec![ShellCommand::CommitText("Q".to_owned())]
    );

    // 3) 语言键长按竖排气泡：滑选到「日本語」并切换日语键盘
    let (xl, yl) = find_key_center(&kb, |a| matches!(a, KeyAction::ToggleLanguage));
    kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Down,
        x: xl,
        y: yl,
        time_ms: 1100,
    });
    let _ = kb.on_tick(1460);
    let lang_popup = kb.choice_popup().expect("language popup").clone();
    assert!(lang_popup.vertical);
    assert_eq!(lang_popup.items.len(), 3);
    // 滑到第 3 项（日本語）的中心 y
    let (ja_start, ja_h) = lang_popup.slots[2];
    let target_y = lang_popup.y + ja_start + ja_h * 0.5;
    let mv = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Move,
        x: xl,
        y: target_y,
        time_ms: 1500,
    });
    assert!(mv.haptic && mv.needs_render);
    assert_eq!(kb.choice_popup().and_then(|p| p.highlighted), Some(2));
    let _ = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Up,
        x: xl,
        y: target_y,
        time_ms: 1550,
    });
    assert_eq!(kb.language(), crate::InputLanguage::Japanese);
    assert!(kb.choice_popup().is_none());
}

#[test]
fn fourteen_key_long_press_upper_and_non_ms_shuangpin_semicolon_hint() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 1) 14 键长按遵守 long_press_upper 开关（#990 ②）
    kb.set_mode(KeyboardMode::FourteenKey);
    let (px, py) = find_key_center(&kb, |a| matches!(a, KeyAction::PairKey { code: 'Q', .. }));
    let mut cfg = kb.gesture_config();
    cfg.long_press_upper = true;
    kb.set_gesture_config(cfg);
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: px,
        y: py,
        time_ms: 100,
    });
    let _ = kb.on_tick(520);
    let popup_upper = kb.choice_popup().expect("14 键长按应弹出候选气泡");
    let hl_idx = popup_upper.highlighted.expect("应有默认高亮项");
    assert_eq!(
        popup_upper.items[hl_idx].title, "Q",
        "开启长按出大写时 14 键默认应高亮大写字母 Q"
    );
    let up_upper = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: px,
        y: py,
        time_ms: 560,
    });
    assert_eq!(
        up_upper.commands,
        vec![ShellCommand::CommitText("Q".to_owned())]
    );

    cfg.long_press_upper = false;
    kb.set_gesture_config(cfg);
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: px,
        y: py,
        time_ms: 700,
    });
    let _ = kb.on_tick(1120);
    let popup_hint = kb.choice_popup().expect("14 键长按气泡");
    let hl_hint = popup_hint.highlighted.expect("默认高亮角标");
    assert_eq!(
        popup_hint.items[hl_hint].title, "1",
        "关闭长按出大写时 14 键默认应高亮角标 1"
    );
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Cancel,
        x: px,
        y: py,
        time_ms: 1150,
    });

    // 2) 微软以外用 `;` 的双拼方案，第二排 `;` 键带 `：` 上滑/长按角标（#990 ②）
    let _ = kb.set_shuangpin("ziguang", false, true);
    kb.set_mode(KeyboardMode::Shuangpin);
    let semi_key = kb
        .layout()
        .keys
        .iter()
        .find(|k| matches!(k.action, KeyAction::Letter { ch: ';', .. }))
        .expect("非微软双拼应保留 ; 键")
        .clone();
    assert_eq!(
        semi_key.sub_label.as_deref(),
        Some("："),
        "非微软双拼 ; 键应提供 ： 角标"
    );
    let sx = semi_key.x + semi_key.width * 0.5;
    let sy = semi_key.y + semi_key.height * 0.5;
    let _ = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Down,
        x: sx,
        y: sy,
        time_ms: 1300,
    });
    let _ = kb.on_tick(1720);
    let semi_popup = kb.choice_popup().expect("非微软双拼 ; 键长按应弹出气泡");
    assert_eq!(
        semi_popup
            .items
            .iter()
            .map(|i| i.title.as_str())
            .collect::<Vec<_>>(),
        vec!["：", ";"]
    );
    let semi_up = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Up,
        x: sx,
        y: sy,
        time_ms: 1760,
    });
    assert_eq!(
        semi_up.commands,
        vec![ShellCommand::CommitText("：".to_owned())]
    );
}

#[test]
fn flick_down_zxcv_emits_edit_actions_and_respects_composing_toggle_and_swipe() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let scale = kb.layout().scale;
    let down_dy = 36.0 * scale;
    assert!(!kb.gesture_config().flick_down_edit, "下滑快捷编辑缺省关");
    let mut cfg = kb.gesture_config();
    cfg.flick_down_edit = true;
    kb.set_gesture_config(cfg);

    // 1) 非组句时 z/x/c/v 下滑分别触发 全选 / 剪切 / 复制 / 粘贴（#948）
    let cases = [
        ('z', crate::EditAction::SelectAll, "全选"),
        ('x', crate::EditAction::Cut, "剪切"),
        ('c', crate::EditAction::Copy, "复制"),
        ('v', crate::EditAction::Paste, "粘贴"),
    ];
    for (idx, (ch, expected, _label)) in cases.into_iter().enumerate() {
        let (kx, ky) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let id = 10 + idx as u64;
        let t = 100 + idx as u64 * 100;
        let _ = kb.on_touch(TouchEvent {
            id,
            phase: TouchPhase::Down,
            x: kx,
            y: ky,
            time_ms: t,
        });
        let mv = kb.on_touch(TouchEvent {
            id,
            phase: TouchPhase::Move,
            x: kx,
            y: ky + down_dy,
            time_ms: t + 20,
        });
        assert!(mv.needs_render, "{ch} 下滑进入快捷编辑应重画提示气泡");
        let up = kb.on_touch(TouchEvent {
            id,
            phase: TouchPhase::Up,
            x: kx,
            y: ky + down_dy,
            time_ms: t + 40,
        });
        assert_eq!(
            up.commands,
            vec![ShellCommand::Edit(expected)],
            "非组句时 {ch} 下滑应发出 {expected:?}"
        );
    }

    // 2) 下滑后缩回原键位应取消编辑手势，松手按正常输入 c 键
    let (cx, cy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'c', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Down,
        x: cx,
        y: cy,
        time_ms: 600,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Move,
        x: cx,
        y: cy + down_dy,
        time_ms: 620,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Move,
        x: cx,
        y: cy,
        time_ms: 640,
    });
    let cancel_back = kb.on_touch(TouchEvent {
        id: 20,
        phase: TouchPhase::Up,
        x: cx,
        y: cy,
        time_ms: 660,
    });
    assert!(
        !cancel_back
            .commands
            .iter()
            .any(|c| matches!(c, ShellCommand::Edit(_))),
        "缩回原键位不应触发编辑命令: {:?}",
        cancel_back.commands
    );
    assert_eq!(kb.session().preedit(), "c");

    // 3) 正在组句中时（preedit = "c"）在 v 上下滑不得触发粘贴
    let (vx, vy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'v', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 21,
        phase: TouchPhase::Down,
        x: vx,
        y: vy,
        time_ms: 700,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 21,
        phase: TouchPhase::Move,
        x: vx,
        y: vy + down_dy,
        time_ms: 720,
    });
    let up_composing = kb.on_touch(TouchEvent {
        id: 21,
        phase: TouchPhase::Up,
        x: vx,
        y: vy + down_dy,
        time_ms: 740,
    });
    assert!(
        !up_composing
            .commands
            .iter()
            .any(|c| matches!(c, ShellCommand::Edit(_))),
        "组句中在 v 上下滑不得触发粘贴: {:?}",
        up_composing.commands
    );

    // 清空组句，关闭 flick_down_edit 开关后下滑也不触发
    kb.reset_session();
    cfg.flick_down_edit = false;
    kb.set_gesture_config(cfg);
    let _ = kb.on_touch(TouchEvent {
        id: 22,
        phase: TouchPhase::Down,
        x: vx,
        y: vy,
        time_ms: 800,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 22,
        phase: TouchPhase::Move,
        x: vx,
        y: vy + down_dy,
        time_ms: 820,
    });
    let up_disabled = kb.on_touch(TouchEvent {
        id: 22,
        phase: TouchPhase::Up,
        x: vx,
        y: vy + down_dy,
        time_ms: 840,
    });
    assert!(
        !up_disabled
            .commands
            .iter()
            .any(|c| matches!(c, ShellCommand::Edit(_))),
        "关闭 flick_down_edit 后下滑不得触发编辑: {:?}",
        up_disabled.commands
    );

    // 4) 开启滑行输入时从 c 横向滑到 n 不得误触复制
    kb.reset_session();
    cfg.flick_down_edit = true;
    cfg.swipe_input = true;
    kb.set_gesture_config(cfg);
    let (nx, ny) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 23,
        phase: TouchPhase::Down,
        x: cx,
        y: cy,
        time_ms: 900,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 23,
        phase: TouchPhase::Move,
        x: (cx + nx) * 0.5,
        y: cy + 4.0 * scale,
        time_ms: 920,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 23,
        phase: TouchPhase::Move,
        x: nx,
        y: ny,
        time_ms: 940,
    });
    let up_swipe = kb.on_touch(TouchEvent {
        id: 23,
        phase: TouchPhase::Up,
        x: nx,
        y: ny,
        time_ms: 960,
    });
    assert!(
        !up_swipe
            .commands
            .iter()
            .any(|c| matches!(c, ShellCommand::Edit(_))),
        "滑行输入横向划过 z/x/c/v 不得误触快捷编辑: {:?}",
        up_swipe.commands
    );
}

#[test]
fn long_press_action_return_key_inserts_literal_newline_directly() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());
    let (rx, ry) = find_key_center(&kb, |a| matches!(a, KeyAction::Return));

    // 1) 普通换行键（无动作文案）长按不挂计时
    let down_plain = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: rx,
        y: ry,
        time_ms: 100,
    });
    assert!(down_plain.next_tick_ms.is_none());
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Cancel,
        x: rx,
        y: ry,
        time_ms: 120,
    });

    // 2) 回车键显示「发送」时，短按走发送动作，长按直接插入 '\n' 且不弹多余气泡，抬手不再触发发送
    kb.set_return_label("发送");
    let tap_cmds = tap_at(&mut kb, 2, rx, ry, 200);
    assert_eq!(tap_cmds, vec![ShellCommand::InsertNewline]);

    let down_send = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Down,
        x: rx,
        y: ry,
        time_ms: 300,
    });
    assert!(down_send.next_tick_ms.is_some());
    let hold = kb.on_tick(700);
    assert!(hold.haptic_hold && hold.needs_render);
    assert!(
        kb.choice_popup().is_none(),
        "长按动作回车键应直接换行，不再弹单选气泡"
    );
    assert_eq!(
        hold.commands,
        vec![ShellCommand::CommitText("\n".to_owned())]
    );
    let up_after_hold = kb.on_touch(TouchEvent {
        id: 3,
        phase: TouchPhase::Up,
        x: rx,
        y: ry,
        time_ms: 740,
    });
    assert!(
        up_after_hold.commands.is_empty(),
        "长按已换行后抬手不得再触发发送: {:?}",
        up_after_hold.commands
    );
}

#[test]
fn nine_key_separator_pushes_apostrophe_and_qwerty_shift_becomes_separator_while_composing() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 1) 九宫格按「1 分词」推入 `'` 而非字符 `'1'`，避免后续数字全掉进未切分尾部（xi'126）
    kb.set_mode(KeyboardMode::NineKey);
    let (x9, y9) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('9')));
    let (x4, y4) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('4')));
    let (x1, y1) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('1')));
    let (x2, y2) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('2')));
    let (x6, y6) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('6')));
    tap_at(&mut kb, 1, x9, y9, 10);
    tap_at(&mut kb, 2, x4, y4, 50);
    tap_at(&mut kb, 3, x1, y1, 90);
    tap_at(&mut kb, 4, x1, y1, 130); // 连续点不重复插入 `''`
    tap_at(&mut kb, 5, x2, y2, 170);
    tap_at(&mut kb, 6, x6, y6, 210);
    let preedit = kb.session().preedit();
    assert!(preedit.contains('\''), "应含分词符: {preedit}");
    assert!(
        !preedit.contains('1'),
        "不应把 '1' 当数字写进 preedit: {preedit}"
    );
    assert!(
        !preedit.ends_with("26"),
        "分词后的数字应正常切分成拼音而非掉进数字尾: {preedit}"
    );

    // 2) 九宫格切英文（26 键，开启英文组句候选）后退格删字母，不得触发九键退回数字
    kb.set_english_candidates(true);
    let (xl, yl) = find_key_center(&kb, |a| matches!(a, KeyAction::ToggleLanguage));
    tap_at(&mut kb, 7, xl, yl, 260);
    assert_eq!(kb.language(), crate::InputLanguage::English);
    for (i, ch) in ['h', 'e', 'l', 'l', 'o'].into_iter().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        tap_at(&mut kb, 10 + i as u64, x, y, 320 + i as u64 * 40);
    }
    let (xb, yb) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    tap_at(&mut kb, 20, xb, yb, 600);
    assert_eq!(kb.session().preedit(), "hell");

    // 3) 切回中文 26 键：组句中按 Shift 键插分词符 `'`（无障碍文案也切为「分词」）
    kb.set_mode(KeyboardMode::Qwerty);
    let (xl2, yl2) = find_key_center(&kb, |a| matches!(a, KeyAction::ToggleLanguage));
    tap_at(&mut kb, 21, xl2, yl2, 660);
    assert_eq!(kb.language(), crate::InputLanguage::Chinese);
    let (xx, yx) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'x', .. }));
    let (xi, yi) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'i', .. }));
    let (xa, ya) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'a', .. }));
    let (xn, yn) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let (xs, ys) = find_key_center(&kb, |a| matches!(a, KeyAction::Shift));
    tap_at(&mut kb, 22, xx, yx, 720);
    tap_at(&mut kb, 23, xi, yi, 760);
    assert!(
        kb.accessibility_nodes().iter().any(|n| n.label == "分词"),
        "中文 26 键组句中 Shift 键应标为「分词」"
    );
    tap_at(&mut kb, 24, xs, ys, 800);
    tap_at(&mut kb, 25, xa, ya, 840);
    tap_at(&mut kb, 26, xn, yn, 880);
    assert_eq!(kb.session().preedit(), "xi'an");
}
