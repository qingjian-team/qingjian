//! 双拼模式入口与注音符号、声调、提交键边界。
use super::support::{compose, key, router};
use qingjian_core::{ModeKeys, ShuangpinScheme};
use qingjian_platform::protocol::{Frame, KeyModifiers, KeyOutcome, PreeditSegment};

/// 输入框与面板拼音行各自的文字和光标；面板没有另给时与输入框相同。
fn lines(frame: &Frame) -> [(String, usize); 2] {
    let text = |segments: &[PreeditSegment]| segments.iter().map(|s| s.text.as_str()).collect();
    let input = (text(&frame.preedit), frame.cursor);
    let window = match frame.window_preedit.as_deref() {
        Some((segments, cursor)) => (text(segments), *cursor),
        None => input.clone(),
    };
    [input, window]
}

/// 「输入框显示按键」「候选窗显示按键」各管一处，光标都落在各自那串文字的对应位置（#1081、#342）。
#[test]
fn shuangpin_key_display_switches_are_independent_and_cursor_matches_text() {
    const LEFT: u32 = 0x25;
    let normal = KeyModifiers::default();
    let (keys, pinyin) = (("kd'fa", 5, 2), ("kai'fa", 6, 3));
    for (raw_preedit, raw_window, input, window) in [
        (false, false, pinyin, pinyin),
        (true, false, keys, pinyin),
        (false, true, pinyin, keys),
        (true, true, keys, keys),
    ] {
        let mut router = router(5);
        router.engine.set_shuangpin(Some(ShuangpinScheme::Xiaohe));
        router.engine.set_shuangpin_raw_preedit(raw_preedit);
        router.engine.set_shuangpin_raw_window(raw_window);
        compose(&mut router, "kdfa", normal);
        let expect = |at_end: bool| {
            [input, window]
                .map(|(text, end, middle)| (text.to_owned(), if at_end { end } else { middle }))
        };
        let context = format!("raw_preedit={raw_preedit} raw_window={raw_window}");
        assert_eq!(lines(&router.current_frame()), expect(true), "{context}");
        key(&mut router, LEFT, None, normal);
        key(&mut router, LEFT, None, normal);
        assert_eq!(lines(&router.current_frame()), expect(false), "{context}");
    }
}

#[test]
fn shuangpin_shift_mode_keys_respect_custom_bindings_and_english() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    router.engine.set_shuangpin(Some(ShuangpinScheme::Xiaohe));
    compose(&mut router, "V1+2", normal);
    assert!(router.engine.expression_mode());
    assert_eq!(
        key(&mut router, 32, Some(' '), normal).1.as_deref(),
        Some("3")
    );
    compose(&mut router, "U4e00", normal);
    assert!(router.engine.question_mode());
    assert_eq!(
        key(&mut router, 32, Some(' '), normal).1.as_deref(),
        Some("一")
    );
    router.engine.set_mode_keys(ModeKeys {
        expression: 'i',
        question: 'v',
        question_mark: false,
    });
    compose(&mut router, "I1+2", normal);
    assert!(router.engine.expression_mode());
    key(&mut router, 27, None, normal);
    let english = KeyModifiers {
        english_mode: true,
        ..normal
    };
    compose(&mut router, "I", english);
    assert!(router.engine.english_mode());
    assert_eq!(key(&mut router, 13, None, english).1.as_deref(), Some("I"));
    key(&mut router, 27, None, english);
    router.engine.set_shuangpin(None);
    assert_eq!(
        key(&mut router, b'I' as u32, Some('I'), normal).0,
        KeyOutcome::Passthrough
    );
}
#[test]
fn zhuyin_symbol_keys_and_tones_are_input_and_enter_selects() {
    let mut router = router(5);
    router.engine.set_zhuyin_mode(true);
    let normal = KeyModifiers::default();
    for c in "0123456789-;,./".chars() {
        let result = key(&mut router, c as u32, Some(c), normal);
        assert_eq!(result.0, KeyOutcome::Consumed, "{c}");
        assert_eq!(router.engine.composition().text(), c.to_string());
        key(&mut router, 27, None, normal);
    }
    // ㄋㄧˇ 对应你；声调前空格补一声，再空格上屏。
    compose(&mut router, "su3", normal);
    let result = key(&mut router, 13, None, normal);
    assert_eq!(result.1.as_deref(), Some("你"));
    compose(&mut router, "su3", normal);
    assert_eq!(
        key(
            &mut router,
            13,
            None,
            KeyModifiers {
                shift: true,
                ..normal
            }
        )
        .1
        .as_deref(),
        Some("ㄋㄧˇ")
    );
    compose(&mut router, "su", normal);
    let tone = key(&mut router, 32, Some(' '), normal);
    assert!(tone.1.is_none());
    assert_eq!(
        key(&mut router, 32, Some(' '), normal).1.as_deref(),
        Some("你")
    );
    compose(&mut router, "su3", normal);
    key(&mut router, 0x28, None, normal);
    let expected = router.current_frame();
    let text = &expected.candidates.items[expected.highlight].text;
    assert_eq!(key(&mut router, 13, None, normal).1.as_ref(), Some(text));
}

#[test]
fn zhuyin_numpad_digits_and_ctrl_punctuation_avoid_conflicts() {
    let mut engine = qingjian_core::Engine::new(
        qingjian_dictionary::Dictionary::parse(
            "你\tni\t100\n拟\tni\t90\n好\thao\t100\n你好\tni hao\t200\n",
        )
        .unwrap(),
    );
    engine.set_zhuyin_mode(true);
    let mut router = crate::dispatch::Router::new(
        engine,
        crate::dispatch::RouterConfig {
            page_size: 5,
            ..Default::default()
        },
    );
    router.handle(qingjian_platform::protocol::ClientMessage::OpenSession {
        session: qingjian_platform::protocol::SessionId(1),
        app: None,
        protocol: qingjian_platform::protocol::PROTOCOL_VERSION,
    });
    let normal = KeyModifiers::default();
    let ctrl = KeyModifiers {
        ctrl: true,
        ..normal
    };

    // Linux 前端传小写 ASCII 键符（c=0x63、l=0x6c 与小键盘 0x60..=0x6F 重叠），不得误判成小键盘
    compose(&mut router, "su3cl3", normal);
    assert_eq!(
        key(&mut router, 13, None, normal).1.as_deref(),
        Some("你好")
    );

    // 小键盘数字 0–9 与运算符在注音下直接放行，不当注音音节键（#397）
    let numpad1 = key(&mut router, 0x61, Some('1'), normal);
    assert_eq!(numpad1.0, KeyOutcome::Passthrough);
    assert!(router.engine.composition().is_empty());

    // 组句中敲小键盘数字：先上屏当前候选，再放行数字
    compose(&mut router, "su3", normal);
    let numpad5 = key(&mut router, 0x65, Some('5'), normal);
    assert_eq!(numpad5.1.as_deref(), Some("你5"));
    assert!(router.engine.composition().is_empty());

    // 非组句下 Ctrl + , . ; / ' - 输出中文标点
    assert_eq!(
        key(&mut router, 0xBC, Some(','), ctrl).1.as_deref(),
        Some("，")
    );
    assert_eq!(
        key(&mut router, 0xBE, Some('.'), ctrl).1.as_deref(),
        Some("。")
    );
    assert_eq!(
        key(&mut router, 0xBA, Some(';'), ctrl).1.as_deref(),
        Some("；")
    );
    assert_eq!(
        key(&mut router, 0xDE, Some('\''), ctrl).1.as_deref(),
        Some("、")
    );

    // 组句中按 Ctrl + , 先上屏当前候选再补逗号
    compose(&mut router, "su3", normal);
    assert_eq!(
        key(&mut router, 0xBC, Some(','), ctrl).1.as_deref(),
        Some("你，")
    );
    assert!(router.engine.composition().is_empty());

    // 方向键选候选中时主键盘数字可选词，不被注音音节（2 = ㄉ）吞掉
    compose(&mut router, "su3", normal);
    key(&mut router, 0x28, None, normal);
    let second = router.current_frame().candidates.items[1].text.clone();
    assert_eq!(
        key(&mut router, b'2' as u32, Some('2'), normal)
            .1
            .as_deref(),
        Some(second.as_str())
    );
    assert!(router.engine.composition().is_empty());

    // 自定义上屏键在注音下生效，同时缺声调时空格仍优先补一声（#1264）
    router.config.commit_keys = qingjian_platform::CommitKeys {
        candidate: qingjian_platform::CommitKey::Space { shift: true }.into(),
        raw: qingjian_platform::CommitKey::Enter { shift: true }.into(),
    };
    compose(&mut router, "su", normal);
    assert!(key(&mut router, 32, Some(' '), normal).1.is_none());
    let shift_space = KeyModifiers {
        shift: true,
        ..normal
    };
    assert_eq!(
        key(&mut router, 32, Some(' '), shift_space).1.as_deref(),
        Some("你")
    );
}

/// 英文模式下问字、表达式的模式键是普通字母：`un` 是英文词的开头，不拆字；`?` 问字与中文模式的 `u` 不受影响（#1353）。
#[test]
fn mode_keys_are_plain_letters_in_english_mode() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    let english = KeyModifiers {
        english_mode: true,
        ..normal
    };
    for word in ["under", "version", "input"] {
        compose(&mut router, word, english);
        assert!(router.engine.english_mode(), "{word}");
        assert!(!router.engine.question_mode() && !router.engine.expression_mode());
        assert_eq!(key(&mut router, 13, None, english).1.as_deref(), Some(word));
    }

    router.engine.set_mode_keys(ModeKeys {
        question_mark: true,
        ..ModeKeys::default()
    });
    compose(&mut router, "?un", english);
    assert!(router.engine.question_mode());
    key(&mut router, 27, None, english);
    compose(&mut router, "un", normal);
    assert!(router.engine.question_mode());
}
