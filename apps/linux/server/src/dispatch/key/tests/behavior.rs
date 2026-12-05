//! 数字缺席、直输、英文候选与小键盘的实际上屏结果。
use super::support::{compose, key, router};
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
/// Shift + 回车原样上屏字母，让出去的空格组句中吃掉不做事；一个符号键也能当上屏键。
#[test]
fn rebound_commit_keys_commit_and_free_space_does_nothing() {
    use qingjian_platform::{CommitKey, CommitKeys};
    let normal = KeyModifiers::default();
    let shift = KeyModifiers {
        shift: true,
        ..normal
    };
    let mut r = router(4);
    r.config.commit_keys = CommitKeys {
        candidate: CommitKey::ENTER,
        raw: CommitKey::Enter { shift: true },
    };
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, normal).1.as_deref(), Some("第1项"));
    compose(&mut r, "qq", normal);
    assert_eq!(key(&mut r, 0x0D, None, shift).1.as_deref(), Some("qq"));
    compose(&mut r, "qq", normal);
    let (outcome, commit, _) = key(&mut r, 0x20, Some(' '), normal);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(r.engine.composition().text(), "qq");
    r.config.commit_keys.candidate = CommitKey::Symbol(';');
    assert_eq!(
        key(&mut r, 0xBA, Some(';'), normal).1.as_deref(),
        Some("第1项")
    );
}
