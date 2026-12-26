//! 组句中「修饰键 + 数字」：译词上屏。

use crate::support::*;

#[test]
fn alt_digit_commits_first_translation() {
    let mut router = router_with(RouterConfig::default());
    let (_, _, frame) = type_letters(&mut router, "nihao");
    let slot = slot_of(&frame, "你好");
    // 缺省译词键（mac ⌥ / Windows Ctrl）+ 数字：上屏那个候选的第一个译词，组句结束。
    let (outcome, commit, after) = press(&mut router, digit_with(slot, TRANSLATE));
    assert_eq!(
        (outcome, commit.as_deref()),
        (KeyOutcome::Consumed, Some("hello"))
    );
    assert!(after.is_empty());
}

#[test]
fn second_translation_key_without_second_sense_is_swallowed() {
    let mut router = router_with(RouterConfig::default());
    let (_, _, frame) = type_letters(&mut router, "nihao");
    let slot = slot_of(&frame, "你好");
    // 样例释义表里「你好」只有一条译文：第二个译词键（Shift+译词键）+ 数字吞掉不动，组句还在。
    let (outcome, commit, after) = press(&mut router, digit_with(slot, TRANSLATE_SECOND));
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(preedit(&after), "ni'hao");
}

#[test]
fn unconfigured_modifier_digit_is_not_a_selection() {
    // Shift+4 就是普通的 `$`；Win+1 没配到快捷键，归应用。
    let mut router = router_with(RouterConfig {
        // 组句中标点进直输段的老行为（`punct_commits` 关），`$` 才会留在拼音行里
        punct_commits: false,
        ..RouterConfig::default()
    });
    type_letters(&mut router, "nihao");
    let (outcome, commit, frame) = press(&mut router, digit_with(4, SHIFT));
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert!(preedit(&frame).contains('$'), "{}", preedit(&frame));
    let (outcome, commit, _) = press(&mut router, digit_with(1, WIN));
    assert_eq!((outcome, commit), (KeyOutcome::Passthrough, None));
}
/// v 模式下 `Ctrl + 数字` 选候选；普通组句里平台缺省的译词键 + 数字仍然是上屏译词，两者不冲突。
#[test]
fn ctrl_digit_selects_in_expression_mode_but_still_translates_otherwise() {
    // 普通组句：平台缺省的译词键（Windows 是 Ctrl，macOS / Linux 是 Alt）+ 数字还是译词
    let mut router = router_with(RouterConfig::default());
    let (_, _, frame) = type_letters(&mut router, "nihao");
    let slot = slot_of(&frame, "你好");
    let (outcome, commit, _) = press(&mut router, digit_with(slot, TRANSLATE));
    assert_eq!(
        (outcome, commit.as_deref()),
        (KeyOutcome::Consumed, Some("hello"))
    );

    // v 模式：选第 N 个候选的键固定是 Ctrl + 数字（三端一致，不跟译词键平台差异走）
    let mut router = router_with(RouterConfig::default());
    type_letters(&mut router, "v1+2");
    let ctrl = KeyModifiers {
        ctrl: true,
        ..ALT_OFF
    };
    let (outcome, commit, _) = press(&mut router, digit_with(2, ctrl));
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(commit.as_deref(), Some("1+2=3"));
}

/// v 模式下只认不带 Shift 的 Ctrl：`Ctrl + Shift + 数字` 不选候选，也不动算式，交给应用。
#[test]
fn shifted_ctrl_digit_does_not_select_in_expression_mode() {
    let mut router = router_with(RouterConfig::default());
    type_letters(&mut router, "v1+2");
    let ctrl_shift = KeyModifiers {
        ctrl: true,
        shift: true,
        ..ALT_OFF
    };
    let (outcome, commit, frame) = press(&mut router, digit_with(2, ctrl_shift));
    assert_eq!((outcome, commit), (KeyOutcome::Passthrough, None));
    assert_eq!(preedit(&frame), "v1+2");
}
