//! 数字缺席、直输、英文候选与小键盘的实际上屏结果。
use super::support::{compose, key, router};
use crate::dispatch::Router;
use qingjian_platform::protocol::{KeyModifiers, KeyOutcome};

#[test]
fn absent_slot_keeps_digit_in_buffer_and_raw_submission() {
    let normal = KeyModifiers::default();
    let mut router = router(5);
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0x36, Some('6'), normal);
    assert_eq!(result.0, KeyOutcome::Consumed);
    assert!(result.1.is_none());
    assert_eq!(key(&mut router, 13, None, normal).1.as_deref(), Some("ni6"));
    compose(&mut router, "qq", normal);
    key(&mut router, 9, None, normal);
    // 末页只有四项，第五个数字不能误选或丢失。
    key(&mut router, 0x35, Some('5'), normal);
    assert_eq!(key(&mut router, 13, None, normal).1.as_deref(), Some("qq5"));
}
#[test]
fn raw_segment_preserves_digit_and_space_exactly_once() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    compose(&mut router, "gpt-6", normal);
    let result = key(&mut router, 32, Some(' '), normal);
    assert_eq!(result.0, KeyOutcome::Consumed);
    assert_eq!(result.1.as_deref(), Some("gpt-6 "));
    assert!(result.2.is_empty());
}
#[test]
fn english_candidates_select_current_page_and_preserve_trailing_space() {
    let mut router = router(1);
    let english = KeyModifiers {
        english_mode: true,
        ..Default::default()
    };
    compose(&mut router, "hel", english);
    let second = key(&mut router, b']' as u32, Some(']'), english).2;
    assert_eq!(second.page, 1);
    assert_eq!(
        key(&mut router, 0x31, Some('1'), english).1,
        Some(second.candidates.items[0].text.clone())
    );
    compose(&mut router, "hel", english);
    let first = key(&mut router, 0, None, english).2.candidates.items[0]
        .text
        .clone();
    let result = key(&mut router, 32, Some(' '), english);
    assert_eq!(result.0, KeyOutcome::Consumed);
    // 紧接上一个数字选出的英文词之后，自动补词间前导空格并保留空格键本身
    assert_eq!(result.1, Some(format!(" {first} ")));
    compose(&mut router, "hel", english);
    key(&mut router, 0x39, Some('9'), english);
    assert_eq!(
        key(&mut router, 13, None, english).1.as_deref(),
        Some("hel9")
    );
}
#[test]
fn keypad_punctuation_is_half_width_and_regular_punctuation_is_full_width() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    for (code, character) in [
        (0x6a, '*'),
        (0x6b, '+'),
        (0x6d, '-'),
        (0x6e, '.'),
        (0x6f, '/'),
    ] {
        let result = key(&mut router, code, Some(character), normal);
        assert_eq!(result.0, KeyOutcome::Passthrough);
        assert!(result.1.is_none());
    }
    assert_eq!(
        key(&mut router, b'.' as u32, Some('.'), normal)
            .1
            .as_deref(),
        Some("。")
    );
}
/// 关掉 `[general] punct_commits`：组句中的标点回到老行为——进英文直输段，不再上屏候选；开回来恢复。
#[test]
fn punct_commits_off_keeps_punctuation_in_raw_segment() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    router.config.punct_commits = false;
    compose(&mut router, "ni", normal);
    assert_eq!(key(&mut router, b',' as u32, Some(','), normal).1, None);
    assert_eq!(
        key(&mut router, 32, Some(' '), normal).1.as_deref(),
        Some("ni, ")
    );
    router.config.punct_commits = true;
    compose(&mut router, "ni", normal);
    assert_eq!(
        key(&mut router, b',' as u32, Some(','), normal)
            .1
            .as_deref(),
        Some("你，")
    );
}
#[test]
fn shift_letter_configuration_does_not_change_caps_or_english() {
    let mut router = router(5);
    let shift = KeyModifiers {
        shift: true,
        ..Default::default()
    };
    assert_eq!(
        key(&mut router, b'N' as u32, Some('N'), shift).0,
        KeyOutcome::Passthrough
    );
    router.config.shift_letter_compose = true;
    router.engine.set_shift_letter_compose(true);
    compose(&mut router, "Ni", shift);
    assert_eq!(
        key(&mut router, 32, Some(' '), shift).1.as_deref(),
        Some("你")
    );
    let caps = KeyModifiers {
        caps: true,
        ..Default::default()
    };
    assert_eq!(
        key(&mut router, b'N' as u32, Some('N'), caps).1.as_deref(),
        Some("N")
    );
    assert!(router.engine.composition().is_empty());
}

/// 上屏键换过（`[shortcut] commit_candidate = "enter"`、`commit_raw = "shift+enter"`）：回车上屏高亮候选、
/// Shift + 回车原样上屏字母，让出去的空格组句中吃掉不做事；支持数组绑定多键与符号键。
#[test]
fn rebound_commit_keys_commit_and_free_space_does_nothing() {
    use qingjian_platform::{CommitKey, CommitKeySet, CommitKeys};
    let normal = KeyModifiers::default();
    let shift = KeyModifiers {
        shift: true,
        ..normal
    };
    let mut r = router(4);
    r.config.commit_keys = CommitKeys {
        candidate: CommitKey::ENTER.into(),
        raw: CommitKey::Enter { shift: true }.into(),
    };
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, normal).1.as_deref(), Some("第1项"));
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, shift).1.as_deref(), Some("qq"));
    compose(&mut r, "qq", normal);
    let (outcome, commit, _) = key(&mut r, 0x20, Some(' '), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "qq");
    r.config.commit_keys.candidate = CommitKey::Symbol(';').into();
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), normal).1.as_deref(),
        Some("第1项")
    );

    // 多个候选上屏键（空格 + 回车）同时生效，Shift + 回车原样上屏
    r.config.commit_keys = CommitKeys {
        candidate: CommitKeySet::from_keys([CommitKey::SPACE, CommitKey::ENTER]),
        raw: CommitKey::Enter { shift: true }.into(),
    };
    compose(&mut r, "qq", normal);
    assert_eq!(
        key(&mut r, 0x20, Some(' '), normal).1.as_deref(),
        Some("第1项")
    );
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, normal).1.as_deref(), Some("第1项"));
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, shift).1.as_deref(), Some("qq"));
}

#[test]
fn quick_select_keys_commit_second_and_third_and_respect_conflicts() {
    use qingjian_core::ShuangpinScheme;
    use qingjian_platform::QuickSelectKeys;

    let normal = KeyModifiers::default();
    let mut r = router(4);
    r.config.quick_select = QuickSelectKeys {
        second: Some(';'),
        third: Some('\''),
    };

    // 非组句状态不截获：`;` 按全角输出 `；`
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), normal).1.as_deref(),
        Some("；")
    );

    // 组句状态选当前页第 2 / 第 3 候选
    compose(&mut r, "qq", normal);
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), normal).1.as_deref(),
        Some("第2项")
    );
    compose(&mut r, "qq", normal);
    assert_eq!(
        key(&mut r, 0xDE, Some('\''), normal).1.as_deref(),
        Some("第3项")
    );

    // 翻到第 2 页后同样作用于当前页的第 2 / 第 3 项（第 6 / 第 7 项）
    compose(&mut r, "qq", normal);
    key(&mut r, 0xDD, Some(']'), normal);
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), normal).1.as_deref(),
        Some("第6项")
    );

    // 候选不足 2 / 3 个时回退原语义：`'` 仍作隔音符进缓冲区
    compose(&mut r, "ni", normal);
    let (outcome, commit, _) = key(&mut r, 0xDE, Some('\''), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "ni'");
    key(&mut r, 0x1B, None, normal);

    // 微软双拼末尾落单声母时 `;` 优先作 `ing` 韵母，不抢选候选
    r.engine.set_shuangpin(Some(ShuangpinScheme::Microsoft));
    compose(&mut r, "t", normal);
    let (outcome, commit, _) = key(&mut r, 0xBA, Some(';'), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "t;");
    key(&mut r, 0x1B, None, normal);
    r.engine.set_shuangpin(None);

    // 英文模式（如 `don't`）与表达式模式不触发
    let english = KeyModifiers {
        english_mode: true,
        ..normal
    };
    compose(&mut r, "hel", english);
    let (outcome, commit, _) = key(&mut r, 0xDE, Some('\''), english);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "hel'");
    key(&mut r, 0x1B, None, english);

    // 翻页键优先于同键位的快速选词
    r.config.page_keys = (';', '\'');
    compose(&mut r, "qq", normal);
    let (outcome, commit, _) = key(&mut r, 0xDE, Some('\''), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
}

#[test]
fn configurable_separator_key_maps_to_core_separator_and_can_be_disabled() {
    let mut r = router(5);
    let normal = KeyModifiers::default();

    // 分词键改成 `\`：按 `\` 推入 Core 隔音符 `'`；`'` 不再分词，当标点先上屏候选
    r.config.separator_key = Some('\\');
    compose(&mut r, "ni", normal);
    let (outcome, commit, _) = key(&mut r, 0xDC, Some('\\'), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "ni'");
    key(&mut r, 0x1B, None, normal);
    compose(&mut r, "ni", normal);
    let (outcome, commit, _) = key(&mut r, 0xDE, Some('\''), normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_some());
    assert!(r.engine.composition().is_empty());

    // 关掉分词键（标点上屏保持缺省）：`'` 同样不进缓冲区
    r.config.separator_key = None;
    compose(&mut r, "ni", normal);
    let (outcome, commit, _) = key(&mut r, 0xDE, Some('\''), normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_some());
    assert!(r.engine.composition().is_empty());

    // 问字模式里的 `'` 是问题的一部分，不管分词键怎么配都进缓冲区
    compose(&mut r, "umu", normal);
    assert!(r.engine.question_mode());
    let (outcome, commit, _) = key(&mut r, 0xDE, Some('\''), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "umu'");
}
/// 数字后的 `.` 只在光标前确实是数字时保持半角：隔了空格、回车或挪了光标就是句号，退格后看剩下的。
#[test]
fn period_after_digit_needs_the_digit_right_before_the_caret() {
    let normal = KeyModifiers::default();
    let digit = |router: &mut Router, c: char| key(router, c as u32, Some(c), normal);
    let period = |router: &mut Router| key(router, 0xBE, Some('.'), normal);
    let mut router = router(5);
    digit(&mut router, '3');
    assert_eq!(period(&mut router).0, KeyOutcome::Passthrough);
    for (code, character) in [
        (0x20, Some(' ')),
        (0x0D, None),
        (0x09, None),
        (0x25, None),
        (0x24, None),
    ] {
        digit(&mut router, '3');
        assert_eq!(
            key(&mut router, code, character, normal).0,
            KeyOutcome::Passthrough
        );
        assert_eq!(period(&mut router).1.as_deref(), Some("。"), "{code:#x}");
    }
    digit(&mut router, '3');
    digit(&mut router, '5');
    key(&mut router, 0x08, None, normal);
    assert_eq!(period(&mut router).0, KeyOutcome::Passthrough);
}
/// 关了 `[general] half_width_period_after_digit`（#1022）：主键盘的点在数字后也出句号，小键盘的点仍是半角。
#[test]
fn period_after_digit_is_full_width_when_switched_off() {
    let normal = KeyModifiers::default();
    let mut router = router(5);
    router.engine.set_half_width_period_after_digit(false);
    key(&mut router, 0x33, Some('3'), normal);
    let result = key(&mut router, 0xBE, Some('.'), normal);
    assert_eq!(result.1.as_deref(), Some("。"));
    key(&mut router, 0x33, Some('3'), normal);
    let result = key(&mut router, 0x6E, Some('.'), normal);
    assert_eq!(result.0, KeyOutcome::Passthrough);
}
