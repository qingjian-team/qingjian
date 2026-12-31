//! `[general] english_digit_space`（#1479）：英文模式数字选词的词尾空格。

use qingjian_platform::protocol::{Frame, KeyModifiers, KeyOutcome};

use super::tests::{key, router};
use crate::dispatch::Router;

/// 持久英文模式（Caps 灭）。
fn english() -> KeyModifiers {
    KeyModifiers {
        english_mode: true,
        ..Default::default()
    }
}

fn digit_space_router(on: bool) -> Router {
    let mut router = router(9);
    router.config.english_digit_space = on;
    router
}

/// 英文模式下敲一串字母，返回最后一次的帧。
fn compose_english(router: &mut Router, text: &str) -> Frame {
    let mut frame = None;
    for c in text.chars() {
        frame = Some(key(router, c as u32, Some(c), english()).2);
    }
    frame.expect("typed at least one letter")
}

/// 开着：数字选中的普通英文词在同一条提交里带一个空格；空格键选词不受影响。
#[test]
fn digit_picked_english_word_gets_one_trailing_space() {
    let mut router = digit_space_router(true);
    let frame = compose_english(&mut router, "hel");
    let second = frame.candidates.items[1].text.clone();
    let (outcome, commit, _) = key(&mut router, 0x32, Some('2'), english());
    assert_eq!(
        (outcome, commit),
        (KeyOutcome::Consumed, Some(format!("{second} ")))
    );

    let frame = compose_english(&mut router, "hel");
    let first = frame.candidates.items[0].text.clone();
    let (_, commit, _) = key(&mut router, 0x20, Some(' '), english());
    assert_eq!(commit, Some(format!("{first} ")));
}

/// 缺省关：数字选词不带空格，与以前一致。
#[test]
fn digit_picked_word_stays_bare_by_default() {
    let mut router = digit_space_router(false);
    let frame = compose_english(&mut router, "hel");
    let second = frame.candidates.items[1].text.clone();
    let (_, commit, _) = key(&mut router, 0x32, Some('2'), english());
    assert_eq!(commit, Some(second));
}
