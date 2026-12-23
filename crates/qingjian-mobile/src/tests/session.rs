//! 会话：输入上下文、成对标点、撤销条、补全，滑行与空格回退，长按角标选择。

use bamboo_slip::{TouchEvent, TouchPhase};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use crate::panel::{ActivePanel, CatalogKind};
use crate::{EditAction, KeyAction, KeyboardMode, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::{SAMPLE_DICT, find_key_center, sample_keyboard, tap_at};

#[test]
fn input_context_pair_punctuation_undo_and_completions() {
    let mut kb = sample_keyboard(SurfaceMetrics::default());

    // 1) 直通态（密码/邮箱）：字母直接上屏，不组句
    kb.set_input_context(true, false, true, false);
    let (nx, ny) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let cmds = tap_at(&mut kb, 1, nx, ny, 10);
    assert_eq!(cmds, vec![ShellCommand::CommitText("n".to_owned())]);
    assert!(!kb.session().is_composing());

    // 2) 数字输入框自动切数字键盘，离开后恢复主布局（不污染用户布局）
    kb.set_input_context(false, false, false, true);
    assert_eq!(kb.mode(), KeyboardMode::Numeric);
    kb.set_input_context(false, false, false, false);
    assert_eq!(kb.mode(), KeyboardMode::Qwerty);

    // 3) 网址框半角标点：组句中按标点先原样落下字母 + 半角标点
    kb.set_input_context(false, true, false, false);
    let _ = tap_at(&mut kb, 2, nx, ny, 20);
    assert!(kb.session().is_composing());
    let (px, py) = find_key_center(&kb, |a| matches!(a, KeyAction::Punct { half: '.', .. }));
    let uri_cmds = tap_at(&mut kb, 3, px, py, 30);
    assert_eq!(
        uri_cmds,
        vec![
            ShellCommand::CommitText("n".to_owned()),
            ShellCommand::CommitText(".".to_owned()),
        ]
    );
    kb.set_input_context(false, false, false, false);

    // 4) 编辑板无选区时禁用复制/剪切，有选区后恢复可用
    kb.set_panel(ActivePanel::edit());
    kb.set_has_selection(false);
    let copy_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "复制")
        .expect("copy node");
    let disabled_cmds = tap_at(
        &mut kb,
        4,
        copy_node.x + copy_node.width * 0.5,
        copy_node.y + copy_node.height * 0.5,
        40,
    );
    assert!(disabled_cmds.is_empty());
    kb.set_has_selection(true);
    let enabled_cmds = tap_at(
        &mut kb,
        5,
        copy_node.x + copy_node.width * 0.5,
        copy_node.y + copy_node.height * 0.5,
        50,
    );
    assert_eq!(enabled_cmds, vec![ShellCommand::Edit(EditAction::Copy)]);
    assert!(kb.close_panel());
    assert!(!kb.has_open_panel());

    // 5) 清空后「撤销」条：点击原样放回
    kb.offer_undo_clear("被清空的句子");
    assert_eq!(kb.session().candidates().len(), 1);
    assert_eq!(kb.session().candidates()[0].word, "撤销");
    let _ = kb.render().expect("render undo offer");
    let undo_node = kb
        .accessibility_nodes()
        .into_iter()
        .find(|n| n.label == "撤销")
        .expect("undo node");
    let undo_cmds = tap_at(
        &mut kb,
        6,
        undo_node.x + undo_node.width * 0.5,
        undo_node.y + undo_node.height * 0.5,
        60,
    );
    assert_eq!(
        undo_cmds,
        vec![ShellCommand::CommitText("被清空的句子".to_owned())]
    );

    // 6) 邮箱后缀补全与字号缩放
    assert!(kb.complete("alice@"));
    assert!(!kb.session().candidates().is_empty());
    kb.set_text_scales(1.15, 1.15);
    assert!(!kb.render().expect("scaled render").is_empty());

    // 7) 成对符号自动补右半边与成对退格（中文模式下上滑角标 “ 自动补成 “” 并退回 1 格，紧接退格发 DeletePair）
    kb.reset_session();
    let (hx, hy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'h', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 8,
        phase: TouchPhase::Down,
        x: hx,
        y: hy,
        time_ms: 80,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 8,
        phase: TouchPhase::Move,
        x: hx,
        y: hy - 90.0,
        time_ms: 100,
    });
    let pair_out = kb.on_touch(TouchEvent {
        id: 8,
        phase: TouchPhase::Up,
        x: hx,
        y: hy - 90.0,
        time_ms: 110,
    });
    assert_eq!(
        pair_out.commands,
        vec![ShellCommand::CommitPair {
            text: "“”".to_owned(),
            back: 1,
        }]
    );
    let (bx, by) = find_key_center(&kb, |a| matches!(a, KeyAction::Backspace));
    let bs_cmds = tap_at(&mut kb, 9, bx, by, 130);
    assert_eq!(
        bs_cmds,
        vec![
            ShellCommand::PrepareBackspace,
            ShellCommand::DeletePair {
                open: "“".to_owned(),
                close: "”".to_owned(),
            }
        ]
    );
}

#[test]
fn session_swipe_space_fallback_and_key_choice() {
    let dict = Dictionary::parse(SAMPLE_DICT).expect("valid sample dictionary");
    let words = qingjian_dictionary::WordList::parse("hello\thello\t1000\nworld\tworld\t900\n")
        .expect("parse english words");
    let engine = Engine::new(dict).with_english(words);
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("create mobile keyboard");
    let mut cfg = kb.gesture_config();
    cfg.voice_hold_space = true;
    cfg.space_cursor = true;
    cfg.flick_symbols = true;
    cfg.swipe_input = true;
    kb.set_gesture_config(cfg);
    kb.set_english_candidates(false);

    // 长按空格触发 VoiceHoldStart，宿主启动失败回调 voice_hold_fallback 后无缝进入光标移动态
    let (sx, sy) = find_key_center(&kb, |a| matches!(a, KeyAction::Space));
    let _ = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Down,
        x: sx,
        y: sy,
        time_ms: 100,
    });
    let tick = kb.on_tick(520);
    assert!(
        tick.commands.contains(&ShellCommand::VoiceHoldStart),
        "长按空格应先请求语音启动: {:?}",
        tick.commands
    );
    assert!(
        kb.voice_hold_fallback(),
        "语音启动失败时应回退到空格光标移动态"
    );
    let moved = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Move,
        x: sx + 80.0,
        y: sy,
        time_ms: 560,
    });
    assert!(
        moved
            .commands
            .iter()
            .any(|c| matches!(c, ShellCommand::MoveCursor(d) if *d > 0)),
        "回退光标态后右滑应发出 MoveCursor: {:?}",
        moved.commands
    );
    let up = kb.on_touch(TouchEvent {
        id: 1,
        phase: TouchPhase::Up,
        x: sx + 80.0,
        y: sy,
        time_ms: 600,
    });
    assert!(
        up.commands.is_empty(),
        "光标态抬手不应额外上屏空格: {:?}",
        up.commands
    );

    // 字母键上滑角标 `?` 在中文全角模式下应经 punctuate() 转为全角「？」
    let (lx, ly) = find_key_center(
        &kb,
        |a| matches!(a, KeyAction::Letter { flick: Some(h), .. } if h == "?"),
    );
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Down,
        x: lx,
        y: ly,
        time_ms: 700,
    });
    let _ = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Move,
        x: lx,
        y: ly - 90.0,
        time_ms: 730,
    });
    let flick_up = kb.on_touch(TouchEvent {
        id: 2,
        phase: TouchPhase::Up,
        x: lx,
        y: ly - 90.0,
        time_ms: 760,
    });
    assert_eq!(
        flick_up.commands,
        vec![ShellCommand::CommitText("？".to_owned())],
        "中文全角模式下上滑 ? 应转为全角 ？"
    );

    // 中文组句期间忽略 Shift、屏蔽空格移光标、切 123 先提交首选
    let (nx, ny) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'n', .. }));
    let (ix, iy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'i', .. }));
    let _ = tap_at(&mut kb, 3, nx, ny, 800);
    let _ = tap_at(&mut kb, 4, ix, iy, 840);
    assert!(kb.session().is_composing());
    let (shx, shy) = find_key_center(&kb, |a| matches!(a, KeyAction::Shift));
    let _ = tap_at(&mut kb, 5, shx, shy, 880);
    let (hx, hy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'h', .. }));
    let (ax, ay) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'a', .. }));
    let (ox, oy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'o', .. }));
    let after_shift = tap_at(&mut kb, 6, hx, hy, 920);
    assert!(
        after_shift.is_empty(),
        "中文组句期间点 Shift 不应切换大写中断组句: {:?}",
        after_shift
    );
    let _ = tap_at(&mut kb, 60, ax, ay, 935);
    let _ = tap_at(&mut kb, 61, ox, oy, 950);
    // 空格横滑在组句期间不发射 MoveCursor
    let _ = kb.on_touch(TouchEvent {
        id: 7,
        phase: TouchPhase::Down,
        x: sx,
        y: sy,
        time_ms: 960,
    });
    let drag_during_comp = kb.on_touch(TouchEvent {
        id: 7,
        phase: TouchPhase::Move,
        x: sx + 100.0,
        y: sy,
        time_ms: 1000,
    });
    assert!(
        !drag_during_comp
            .commands
            .iter()
            .any(|c| matches!(c, ShellCommand::MoveCursor(_))),
        "组句期间空格横滑不应发射 MoveCursor"
    );
    let _ = kb.on_touch(TouchEvent {
        id: 7,
        phase: TouchPhase::Up,
        x: sx + 100.0,
        y: sy,
        time_ms: 1020,
    });
    // 组句期间点 123 应先提交首候选
    let expected_lead = kb.session().candidates()[0].word.clone();
    let (num_x, num_y) = find_key_center(&kb, |a| {
        matches!(a, KeyAction::SwitchMode(KeyboardMode::Numeric))
    });
    let switch_cmds = tap_at(&mut kb, 8, num_x, num_y, 1060);
    assert_eq!(switch_cmds, vec![ShellCommand::CommitText(expected_lead)]);
    assert_eq!(kb.mode(), KeyboardMode::Numeric);

    // 九宫格空组句按 1 无操作；侧栏标点在半角设置下走 punctuate() 输出半角
    kb.set_mode(KeyboardMode::NineKey);
    let (d1x, d1y) = find_key_center(&kb, |a| matches!(a, KeyAction::NineKeyDigit('1')));
    let d1_cmds = tap_at(&mut kb, 9, d1x, d1y, 1120);
    assert!(d1_cmds.is_empty(), "九宫格空组句按 1 不应上屏逗号");
    let mut opts = crate::MobileOptions {
        full_width_punctuation: false,
        pair_punctuation: true,
        ..Default::default()
    };
    kb.set_options(&opts);
    let (side_x, side_y, side_w, side_h) = kb.layout().side_bounds.expect("nine key side bounds");
    let side_cmds = tap_at(
        &mut kb,
        10,
        side_x + side_w * 0.5,
        side_y + side_h * 0.1,
        1160,
    );
    assert_eq!(
        side_cmds,
        vec![ShellCommand::CommitText(",".to_owned())],
        "九宫格半角模式下侧栏逗号应经 punctuate() 输出半角 ,"
    );

    // 符号面板提交 `（` 触发成对补全，拆词/纯文本提交 `（` 不触发成对补全
    opts.full_width_punctuation = true;
    kb.set_options(&opts);
    kb.set_mode(KeyboardMode::Qwerty);
    let (sym_x, sym_y) = find_key_center(&kb, |a| matches!(a, KeyAction::OpenSymbolsPanel));
    let _ = tap_at(&mut kb, 101, sym_x, sym_y, 1175);
    assert!(matches!(
        kb.active_panel(),
        ActivePanel::Catalog {
            kind: CatalogKind::Symbols,
            ..
        }
    ));
    kb.close_panel();
    // 直接通过 InputSession 验证 commit_symbol 与 commit_text_raw 的成对补全语义分离
    let mut direct_session = crate::session::InputSession::new(Engine::new(
        Dictionary::parse(SAMPLE_DICT).expect("dict"),
    ));
    direct_session.set_options(&opts);
    let sym_cmds = direct_session.commit_symbol("（");
    assert!(
        sym_cmds
            .iter()
            .any(|c| matches!(c, ShellCommand::CommitPair { .. })),
        "符号提交（应触发成对补全: {:?}",
        sym_cmds
    );
    let raw_cmds = direct_session.commit_text_raw("（");
    assert_eq!(
        raw_cmds,
        vec![ShellCommand::CommitText("（".to_owned())],
        "纯文本面板提交（不应触发成对补全"
    );

    // 日语禁用滑行；英文 Shift+滑行套用首字母大写并消耗 Shift
    kb.set_mode(KeyboardMode::Qwerty);
    let _ = kb.choose_language(crate::InputLanguage::Japanese);
    let (hx, hy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'h', .. }));
    let (ox, oy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'o', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 11,
        phase: TouchPhase::Down,
        x: hx,
        y: hy,
        time_ms: 1200,
    });
    let ja_move = kb.on_touch(TouchEvent {
        id: 11,
        phase: TouchPhase::Move,
        x: ox,
        y: oy,
        time_ms: 1240,
    });
    assert!(!ja_move.needs_render, "日语模式下不应进入滑行轨迹重绘");
    let _ = kb.on_touch(TouchEvent {
        id: 11,
        phase: TouchPhase::Up,
        x: ox,
        y: oy,
        time_ms: 1260,
    });
    kb.reset_session();

    let _ = kb.choose_language(crate::InputLanguage::English);
    let (shx, shy) = find_key_center(&kb, |a| matches!(a, KeyAction::Shift));
    let _ = tap_at(&mut kb, 12, shx, shy, 1300);
    let (hx, hy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'h', .. }));
    let (ex, ey) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'e', .. }));
    let (lx, ly) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'l', .. }));
    let (ox, oy) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'o', .. }));
    let _ = kb.on_touch(TouchEvent {
        id: 13,
        phase: TouchPhase::Down,
        x: hx,
        y: hy,
        time_ms: 1340,
    });
    for (step, (px, py)) in [(ex, ey), (lx, ly), (ox, oy)].into_iter().enumerate() {
        let _ = kb.on_touch(TouchEvent {
            id: 13,
            phase: TouchPhase::Move,
            x: px,
            y: py,
            time_ms: 1360 + step as u64 * 20,
        });
    }
    let swipe_up = kb.on_touch(TouchEvent {
        id: 13,
        phase: TouchPhase::Up,
        x: ox,
        y: oy,
        time_ms: 1430,
    });
    assert!(
        swipe_up.commands.iter().any(|c| match c {
            ShellCommand::CommitText(s) =>
                s.chars().next().is_some_and(|ch| ch.is_ascii_uppercase()),
            _ => false,
        }),
        "英文 Shift+滑行应按 Shift 首字母大写上屏: {:?}",
        swipe_up.commands
    );

    // 密码框直通态打开再关闭常用语输入码覆写，应恢复底层 direct_input=true
    let _ = kb.choose_language(crate::InputLanguage::Chinese);
    kb.set_input_context(true, false, true, false);
    assert!(kb.session().direct_input());
    kb.set_code_input_mode(true);
    assert!(kb.session().direct_input());
    kb.set_code_input_mode(false);
    assert!(
        kb.session().direct_input(),
        "关闭浮层输入码模式后应恢复底层密码框 direct_input=true"
    );
}

#[test]
fn question_mode_u_works_in_qwerty_shuangpin_and_cloud_bridge() {
    use std::sync::Arc;

    use qingjian_core::PredictionPolicy;
    use qingjian_predict::chat::ChatPolicy;

    use crate::ffi::cloud_bridge::BridgePredictor;

    let mut kb = sample_keyboard(SurfaceMetrics::default());
    kb.set_mode(KeyboardMode::Qwerty);

    // 1. 全键盘 `umumumu` 本地拆字出「森」并带读音提示
    for (idx, ch) in "umumumu".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 200 + idx as u64, x, y, 100 + idx as u64 * 40);
    }
    assert_eq!(kb.session().preedit(), "umu'mu'mu");
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("森"),
        "全键盘 umumumu 应进入 u 问字拆字并首选「森」"
    );
    assert!(
        !kb.session().candidates()[0].gloss.is_empty(),
        "无学习词典释义时 u 模式候选应展示读音提示"
    );
    kb.reset_session();

    // 2. 全键盘云问字 `usangemu`：中途收到 iOS textDidChange 风格的 set_surrounding 不得顶掉在途问字请求
    let chat = Arc::new(ChatPolicy::new("https://api.example.com", "m", "none"));
    let (predictor, state) = BridgePredictor::new(
        PredictionPolicy {
            automatic: true,
            slots: 2,
            sentence: true,
            max_items: 4,
            ..PredictionPolicy::default()
        },
        "https://api.example.com",
        chat,
    );
    kb.set_predictor(Box::new(predictor));
    for (idx, ch) in "usangemu".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 300 + idx as u64, x, y, 600 + idx as u64 * 40);
    }
    let outbound = state
        .lock()
        .unwrap()
        .take_outbound_json()
        .expect("question prediction request should be queued");
    let parsed: serde_json::Value = serde_json::from_str(&outbound).unwrap();
    let seq = parsed["seq"].as_u64().expect("seq");
    // 模拟 iOS setMarkedText 之后异步触发的 textDidChange -> set_surrounding
    kb.set_surrounding("前面文字usang'e'mu".to_owned(), String::new());
    let reply = serde_json::json!({
        "choices": [{ "message": { "content": r#"{"answers":[{"text":"森","pinyin":"sēn"}]}"# } }]
    })
    .to_string();
    assert!(
        state.lock().unwrap().push_response(seq, 200, &reply),
        "问字响应不应因 set_surrounding 序号漂移而被丢弃"
    );
    assert!(kb.poll_prediction());
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("森")
    );
    kb.reset_session();

    // 3. 双拼模式下 Shift+U 进入问字模式，而非把大写 U 直接上屏
    kb.set_mode(KeyboardMode::Shuangpin);
    kb.set_shuangpin("xiaohe", false, true);
    let (sh_x, sh_y) = find_key_center(&kb, |a| matches!(a, KeyAction::Shift));
    let _ = tap_at(&mut kb, 400, sh_x, sh_y, 1200);
    let (u_x, u_y) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'u', .. }));
    let up = tap_at(&mut kb, 401, u_x, u_y, 1240);
    assert!(
        up.is_empty(),
        "双拼 Shift+U 应进入问字模式而非直接上屏 U: {:?}",
        up
    );
    for (idx, ch) in "mumumu".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 410 + idx as u64, x, y, 1280 + idx as u64 * 40);
    }
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("森"),
        "双拼 Shift+U 后输入 mumumu 应出「森」"
    );
    kb.reset_session();

    // 4. u 码点输入切 123 数字键盘时不得把 `u` 提前顶上屏
    kb.set_mode(KeyboardMode::Qwerty);
    let (u_x, u_y) = find_key_center(&kb, |a| matches!(a, KeyAction::Letter { ch: 'u', .. }));
    let _ = tap_at(&mut kb, 500, u_x, u_y, 1800);
    let (num_x, num_y) = find_key_center(&kb, |a| {
        matches!(a, KeyAction::SwitchMode(KeyboardMode::Numeric))
    });
    let switch = tap_at(&mut kb, 501, num_x, num_y, 1840);
    assert!(
        switch.is_empty(),
        "u 码点输入切数字键盘时不应把 u 提前上屏: {:?}",
        switch
    );
    assert_eq!(kb.session().preedit(), "u");
}

#[test]
fn late_cloud_prediction_waits_for_idle_strip_and_guards_tap() {
    use crate::ffi::cloud_bridge::BridgePredictor;
    use qingjian_core::{Engine, PredictionPolicy};
    use qingjian_dictionary::Dictionary;
    use qingjian_learning::FrequencyLearner;
    use qingjian_predict::chat::ChatPolicy;
    use std::sync::Arc;

    let dict = Dictionary::parse(
        "天气\ttian qi\t10000\n天启\ttian qi\t9000\n天齐\ttian qi\t8000\n田七\ttian qi\t7000\n",
    )
    .expect("valid dict");
    let engine = Engine::new(dict).with_learner(Box::new(FrequencyLearner::default()));
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("mobile keyboard init");
    let chat = Arc::new(ChatPolicy::new("https://api.example.com", "m", "none"));
    let (predictor, state) = BridgePredictor::new(
        PredictionPolicy {
            automatic: true,
            slots: 2,
            sentence: true,
            max_items: 4,
            ..PredictionPolicy::default()
        },
        "https://api.example.com",
        chat,
    );
    kb.set_predictor(Box::new(predictor));

    // 输入 tianqi，得到本地候选：天气、天启、天齐、田七
    for (idx, ch) in "tianqi".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 600 + idx as u64, x, y, 100 + idx as u64 * 40);
    }
    let before: Vec<String> = kb
        .session()
        .candidates()
        .iter()
        .map(|c| c.word.clone())
        .collect();
    assert_eq!(before.first().map(String::as_str), Some("天气"));
    assert_eq!(before.get(1).map(String::as_str), Some("天启"));

    // 1) 手指正按在候选条上时，晚到的云联想不得插队（issue #1330）
    let outbound = state
        .lock()
        .unwrap()
        .take_outbound_json()
        .expect("compose prediction request");
    let seq = serde_json::from_str::<serde_json::Value>(&outbound).unwrap()["seq"]
        .as_u64()
        .unwrap();
    let reply = serde_json::json!({
        "choices": [{
            "message": {
                "content": r#"{"words":[{"text":"天琦","pinyin":"tian qi"}],"sentence":"天气真不错"}"#
            }
        }]
    })
    .to_string();
    assert!(state.lock().unwrap().push_response(seq, 200, &reply));

    let strip_y = kb.layout().strip_height_px * 0.5;
    let _ = kb.on_touch(TouchEvent {
        id: 700,
        phase: TouchPhase::Down,
        x: 120.0,
        y: strip_y,
        time_ms: 500,
    });
    assert!(
        !kb.poll_prediction(),
        "手指按在候选条上时不得插入晚到的云联想"
    );
    let _ = kb.on_touch(TouchEvent {
        id: 700,
        phase: TouchPhase::Cancel,
        x: 120.0,
        y: strip_y,
        time_ms: 520,
    });

    // 2) 空闲态收到云联想：插在本地首选之后
    kb.reset_session();
    for (idx, ch) in "tianqi".chars().enumerate() {
        let (x, y) = find_key_center(
            &kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(&mut kb, 710 + idx as u64, x, y, 600 + idx as u64 * 40);
    }
    let outbound2 = state
        .lock()
        .unwrap()
        .take_outbound_json()
        .expect("second prediction request");
    let seq2 = serde_json::from_str::<serde_json::Value>(&outbound2).unwrap()["seq"]
        .as_u64()
        .unwrap();
    assert!(state.lock().unwrap().push_response(seq2, 200, &reply));
    assert!(kb.poll_prediction());
    let after: Vec<String> = kb
        .session()
        .candidates()
        .iter()
        .map(|c| c.word.clone())
        .collect();
    assert_eq!(after.first().map(String::as_str), Some("天气"));
    assert_eq!(after.get(1).map(String::as_str), Some("天气真不错"));
    let cloud_idx = after
        .iter()
        .position(|w| w == "天琦")
        .expect("云词天琦应紧跟云整句");
    assert_eq!(cloud_idx, 2, "云词应紧跟云整句: {after:?}");

    // 3) 刚插入保护期内，点击云词应被忽略（不误选也不学习）
    assert!(kb.session().is_cloud_tap_guarded(cloud_idx));

    // 4) 删除云词与云整句：立即移除并写入云屏蔽表（issue #1331）
    let sentence_idx = kb
        .session()
        .candidates()
        .iter()
        .position(|c| c.word == "天气真不错")
        .expect("云整句存在");
    assert_eq!(
        kb.session().candidate_action_label(sentence_idx),
        Some(("删除", "不再推荐"))
    );
    let notice = kb.session_mut().forget_candidate(sentence_idx).unwrap();
    assert!(notice.contains("天气真不错"), "unexpected notice: {notice}");
    assert!(
        !kb.session()
            .candidates()
            .iter()
            .any(|c| c.word == "天气真不错"),
        "删除云整句后应立即从候选条消失"
    );

    // 5) 未学过的系统词库词：长按应显示「降权 / 往后挪」并真正往后移动（issue #1018）
    assert_eq!(
        kb.session().candidate_action_label(0),
        Some(("降权", "往后挪"))
    );
    let demote_notice = kb.session_mut().forget_candidate(0).unwrap();
    assert!(
        demote_notice.contains("天气"),
        "unexpected notice: {demote_notice}"
    );
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("天启"),
        "对未学过的系统词「天气」降权后应让位于「天启」"
    );

    // 6) 候选展开网格内长按候选格，同样弹出「降权 / 往后挪」气泡并能直接降权（issue #1018）
    kb.set_panel(crate::panel::ActivePanel::candidate_grid());
    let grid_x = 40.0 * kb.layout().scale;
    let grid_y = kb.layout().strip_height_px + 28.0 * kb.layout().scale;
    let _ = kb.on_touch(TouchEvent {
        id: 800,
        phase: TouchPhase::Down,
        x: grid_x,
        y: grid_y,
        time_ms: 2000,
    });
    let hold = kb.on_tick(2360);
    assert!(hold.needs_render, "候选展开网格长按 360ms 应弹出长按气泡");
    let popup = kb.choice_popup().expect("展开网格长按气泡应存在").clone();
    let px = popup.x + popup.width * 0.5;
    let py = popup.y + popup.height * 0.5;
    let _ = kb.on_touch(TouchEvent {
        id: 800,
        phase: TouchPhase::Move,
        x: px,
        y: py,
        time_ms: 2400,
    });
    let up = kb.on_touch(TouchEvent {
        id: 800,
        phase: TouchPhase::Up,
        x: px,
        y: py,
        time_ms: 2440,
    });
    assert!(
        up.commands
            .iter()
            .any(|c| matches!(c, ShellCommand::ShowNotice(msg) if msg.contains("天启"))),
        "展开网格长按降权应给出提示: {:?}",
        up.commands
    );
    assert_eq!(
        kb.session().candidates().first().map(|c| c.word.as_str()),
        Some("天气"),
        "展开网格把「天启」降权后首位应回到「天气」"
    );
}

#[test]
fn wubi_mode_loads_bundled_table_and_ranks_exact_code() {
    let dir = std::env::temp_dir().join(format!("qj-mobile-wubi-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("dict.tsv"),
        "刚刚\tgang gang\t500\n哥哥\tge ge\t400\n",
    )
    .unwrap();
    std::fs::write(dir.join("wubi86.qj"), "一\tg\t1000\n五\tgg\t800\n").unwrap();

    let mut kb = MobileKeyboard::open(&dir, None, SurfaceMetrics::default(), false).unwrap();
    let _ = kb.set_wubi(true, true);
    let _ = kb.set_mode(KeyboardMode::Wubi);
    let _ = kb.session_mut().push_letter('g', false);
    let _ = kb.session_mut().push_letter('g', false);
    let words: Vec<&str> = kb
        .session()
        .candidates()
        .iter()
        .map(|c| c.word.as_str())
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        words.first().copied(),
        Some("五"),
        "五笔 gg 首位应为「五」: {words:?}"
    );
}
