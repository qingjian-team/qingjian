//! 选项：通讯录、可遗忘候选、九宫格划键、英文 Shift、注音与游戏键盘。

use bamboo_slip::{TouchEvent, TouchPhase};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use crate::panel::ActivePanel;
use crate::{KeyAction, KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::{SAMPLE_DICT, find_key_center, tap_at};

#[test]
fn contacts_forgettable_nine_key_flick_english_shift_zhuyin_and_game_keyboard() {
    // 1) 通讯录电话/邮箱补全在光标更新 complete(before_cursor) 后不得被清空
    let dict = Dictionary::parse(SAMPLE_DICT).expect("valid sample dictionary");
    let words =
        qingjian_dictionary::WordList::parse("company\tcompany\t1000\ncomputer\tcomputer\t900\n")
            .expect("valid english words");
    let engine = Engine::new(dict)
        .with_english(words)
        .with_learner(Box::new(qingjian_learning::FrequencyLearner::default()));
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("mobile keyboard init");
    let count = kb.set_contacts_json_with_details(
        r#"[{"name":"张三","details":["13800138000","zs@example.com"]}]"#,
        true,
    );
    assert_eq!(count, 1);
    let mut t = 100;
    for ch in ['z', 'h', 'a', 'n', 'g', 's', 'a', 'n'] {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 1, x, y, t);
        t += 40;
    }
    let _ = kb.render();
    let contact_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "张三")
        .expect("联系人「张三」应出现在候选条中");
    let cmds = tap_at(
        &mut kb,
        2,
        contact_node.x + contact_node.width * 0.5,
        contact_node.y + contact_node.height * 0.5,
        t,
    );
    assert_eq!(cmds, vec![ShellCommand::CommitText("张三".to_owned())]);
    assert!(
        kb.session()
            .candidates()
            .iter()
            .any(|c| c.word == "13800138000"),
        "选中联系人后应展示电话详情"
    );
    // 模拟 onUpdateSelection 触发 complete("张三")：应保留电话详情不消失
    assert!(!kb.complete("张三"));
    assert!(
        kb.session()
            .candidates()
            .iter()
            .any(|c| c.word == "13800138000"),
        "complete(\"张三\") 后电话详情不得瞬间消失"
    );
    // 光标移到别处后再调用 complete：详情正常消失
    assert!(kb.complete("你好"));
    assert!(kb.session().candidates().is_empty());

    // 2) 快捷候选（Shortcut，如 rq 日期）不可删除且无释义时不弹气泡；
    //    普通中文词仅有「删除」时不预选，原位松手不得误删，滑入气泡松手才删并返回 ShowNotice
    for (i, ch) in ['r', 'q'].into_iter().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 15 + i as u64, x, y, t);
        t += 40;
    }
    let _ = kb.render();
    if let Some(sc_idx) =
        (0..kb.session().candidates().len()).find(|&idx| !kb.session().candidate_forgettable(idx))
    {
        let sc_word = kb.session().candidates()[sc_idx].word.clone();
        if let Some(sc_node) = kb
            .accessibility_nodes()
            .into_iter()
            .find(|n| n.label == sc_word)
        {
            let sx = sc_node.x + sc_node.width * 0.5;
            let sy = sc_node.y + sc_node.height * 0.5;
            let _ = kb.on_touch(TouchEvent {
                id: 19,
                phase: TouchPhase::Down,
                x: sx,
                y: sy,
                time_ms: 900,
            });
            let hold_shortcut = kb.on_tick(1300);
            assert!(
                !hold_shortcut.haptic_hold,
                "无释义且不可忘的快捷候选长按不应弹出选择气泡"
            );
            let _ = kb.on_touch(TouchEvent {
                id: 19,
                phase: TouchPhase::Cancel,
                x: sx,
                y: sy,
                time_ms: 1350,
            });
        }
    }
    kb.reset_session();

    for ch in ['n', 'i', 'h', 'a', 'o'] {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 3, x, y, t);
        t += 40;
    }
    let _ = kb.render();
    let cand_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "你好")
        .expect("候选条应包含「你好」");
    let cx = cand_node.x + cand_node.width * 0.5;
    let cy = cand_node.y + cand_node.height * 0.5;
    assert!(
        kb.session().candidate_forgettable(0),
        "中文候选「你好」可遗忘学习记录"
    );
    // 长按弹出「删除」气泡后原位直接松手：不得误删
    let _ = kb.on_touch(TouchEvent {
        id: 28,
        phase: TouchPhase::Down,
        x: cx,
        y: cy,
        time_ms: 1900,
    });
    let hold_forgettable = kb.on_tick(2300);
    assert!(hold_forgettable.haptic_hold, "可忘词长按应弹出「删除」气泡");
    let up_no_drag = kb.on_touch(TouchEvent {
        id: 28,
        phase: TouchPhase::Up,
        x: cx,
        y: cy,
        time_ms: 2350,
    });
    assert!(
        up_no_drag.commands.is_empty(),
        "仅有删除项时原位松手绝不得误删词: {:?}",
        up_no_drag.commands
    );
    // 再次长按并下滑进气泡区松手：应确认删词并返回 ShowNotice
    let _ = kb.on_touch(TouchEvent {
        id: 29,
        phase: TouchPhase::Down,
        x: cx,
        y: cy,
        time_ms: 2400,
    });
    let _ = kb.on_tick(2800);
    let _ = kb.on_touch(TouchEvent {
        id: 29,
        phase: TouchPhase::Move,
        x: cx,
        y: kb.layout().strip_height_px + 24.0 * kb.layout().scale,
        time_ms: 2850,
    });
    let up_dragged = kb.on_touch(TouchEvent {
        id: 29,
        phase: TouchPhase::Up,
        x: cx,
        y: kb.layout().strip_height_px + 24.0 * kb.layout().scale,
        time_ms: 2900,
    });
    assert!(
        up_dragged
            .commands
            .iter()
            .any(|c| matches!(c, ShellCommand::ShowNotice(msg) if !msg.is_empty())),
        "滑入删除气泡松手应删词并给出 ShowNotice 反馈: {:?}",
        up_dragged.commands
    );
    kb.reset_session();

    // 3) 九宫格数字键快打轻微上漂（< 30pt）不误触上滑，明确竖直上滑（>= 30pt）直接输入对应数字
    kb.set_mode(KeyboardMode::NineKey);
    let (d5x, d5y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('5')));
    // 22pt 轻微上漂：不得误触出数字，保持正常入码组句
    let _ = kb.on_touch(TouchEvent {
        id: 29,
        phase: TouchPhase::Down,
        x: d5x,
        y: d5y,
        time_ms: 2900,
    });
    let drift5 = kb.on_touch(TouchEvent {
        id: 29,
        phase: TouchPhase::Move,
        x: d5x,
        y: d5y - 66.0,
        time_ms: 2920,
    });
    assert!(!drift5.needs_render, "九宫格 22pt 轻微上漂不应误触数字上滑");
    let up_drift5 = kb.on_touch(TouchEvent {
        id: 29,
        phase: TouchPhase::Up,
        x: d5x,
        y: d5y - 66.0,
        time_ms: 2940,
    });
    assert!(
        up_drift5.commands.is_empty(),
        "轻微上漂抬手应正常组句而非上屏数字"
    );
    kb.reset_session();

    // 35pt 明确竖直上滑：应触发数字气泡并上屏数字 '5'
    let _ = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Down,
        x: d5x,
        y: d5y,
        time_ms: 3000,
    });
    let mv5 = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Move,
        x: d5x,
        y: d5y - 105.0,
        time_ms: 3030,
    });
    assert!(mv5.needs_render, "九宫格明确上滑应触发数字气泡重绘");
    let up5 = kb.on_touch(TouchEvent {
        id: 30,
        phase: TouchPhase::Up,
        x: d5x,
        y: d5y - 105.0,
        time_ms: 3060,
    });
    assert_eq!(up5.commands, vec![ShellCommand::CommitText("5".to_owned())]);

    // 组句中快打从 8 赶往 3 带出 (+23, -40)pt 斜上滑：不得误触出数字 '8' 打断中文组句
    let (d9x, d9y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('9')));
    let (d6x, d6y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('6')));
    let (d8x, d8y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('8')));
    let _ = tap_at(&mut kb, 31, d9x, d9y, 3100);
    let _ = tap_at(&mut kb, 31, d6x, d6y, 3140);
    let _ = tap_at(&mut kb, 31, d5x, d5y, 3180);
    assert!(kb.session().is_composing());
    let _ = kb.on_touch(TouchEvent {
        id: 32,
        phase: TouchPhase::Down,
        x: d8x,
        y: d8y,
        time_ms: 3220,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 32,
        phase: TouchPhase::Move,
        x: d8x + 69.0,
        y: d8y - 120.0,
        time_ms: 3245,
    });
    let up8 = kb.on_touch(TouchEvent {
        id: 32,
        phase: TouchPhase::Up,
        x: d8x + 69.0,
        y: d8y - 120.0,
        time_ms: 3266,
    });
    assert!(
        up8.commands.is_empty(),
        "九宫格组句中快打斜上滑不得把前文连同数字顶上屏: {:?}",
        up8.commands
    );
    assert!(kb.session().is_composing(), "组句状态应保持连贯不断开");
    kb.reset_session();

    // 4) 单字组句时按删除删空再上滑，不得发 ClearBeforeCursor 误清输入框全文
    kb.set_mode(KeyboardMode::Qwerty);
    let (nx, ny) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let _ = tap_at(&mut kb, 31, nx, ny, 3200);
    assert!(kb.session().is_composing());
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let bs_down = kb.on_touch(TouchEvent {
        id: 32,
        phase: TouchPhase::Down,
        x: bx,
        y: by,
        time_ms: 3300,
    });
    assert!(bs_down.commands.is_empty(), "删完单字拼音留在组句内部");
    assert!(!kb.session().is_composing());
    let _ = kb.on_touch(TouchEvent {
        id: 32,
        phase: TouchPhase::Move,
        x: bx,
        y: by - 85.0,
        time_ms: 3340,
    });
    let bs_up = kb.on_touch(TouchEvent {
        id: 32,
        phase: TouchPhase::Up,
        x: bx,
        y: by - 85.0,
        time_ms: 3370,
    });
    assert!(
        !bs_up.commands.contains(&ShellCommand::ClearBeforeCursor),
        "单字组句按删除删空后上滑绝不得清空输入框全文: {:?}",
        bs_up.commands
    );

    // 5) 英文开启候选时 Shift + 字母不中断组句，正常给出首字母大写候选
    kb.set_english_candidates(true);
    let _ = kb.choose_language(crate::InputLanguage::English);
    let (shx, shy) = find_key_center(&kb, |a| matches!(a, KeyAction::Shift));
    let _ = tap_at(&mut kb, 40, shx, shy, 4000);
    for (i, ch) in ['c', 'o', 'm', 'p'].into_iter().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let cmds = tap_at(&mut kb, 41 + i as u64, x, y, 4060 + i as u64 * 40);
        assert!(cmds.is_empty(), "英文大写字母也应留在组句中出候选");
    }
    assert!(kb.session().is_composing());
    assert!(
        kb.session()
            .candidates()
            .iter()
            .any(|c| c.word == "Company"),
        "应出现首字母大写的 Company 候选，实际为 {:?}",
        kb.session().candidates()
    );
    kb.reset_session();

    // 6) 注音模式回车 / settle_session 提交首候选汉字而非大千 ASCII
    let _ = kb.choose_language(crate::InputLanguage::Chinese);
    kb.set_mode(KeyboardMode::Zhuyin);
    for (i, code) in ['s', 'u', '3'].into_iter().enumerate() {
        let (x, y) = find_key_center(&kb, |a| matches!(a, KeyAction::ZhuyinKey(c) if *c == code));
        let _ = tap_at(&mut kb, 46 + i as u64, x, y, 4500 + i as u64 * 40);
    }
    assert!(
        !kb.session().candidates().is_empty(),
        "注音 su3 应产出「你」候选"
    );
    let expected = kb.session().candidates()[0].word.clone();
    let settled = kb.settle_session();
    assert_eq!(settled, vec![ShellCommand::CommitText(expected)]);

    // 7) 功能面板支持动态显示「游戏键盘」并点击触发 ToggleGameKeyboard
    kb.set_mode(KeyboardMode::Qwerty);
    kb.set_game_keyboard(Some(false));
    kb.set_panel(ActivePanel::functions(0));
    let _ = kb.render();
    let game_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "游戏键盘")
        .expect("开启入口后功能面板应包含「游戏键盘」");
    let cmds = tap_at(
        &mut kb,
        50,
        game_node.x + game_node.width * 0.5,
        game_node.y + game_node.height * 0.5,
        5000,
    );
    assert_eq!(cmds, vec![ShellCommand::ToggleGameKeyboard]);
}
