//! 按词跳快捷键：只在组句时拿走；首选是整句时定住第一个词，跳不动也吃掉（组句中不粘贴）。
use super::tests::{compose, key};
use crate::dispatch::{Router, RouterConfig};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;
use qingjian_platform::KeyCombo;
use qingjian_platform::protocol::{
    ClientMessage, KeyModifiers, KeyOutcome, PROTOCOL_VERSION, SessionId,
};

const V: u32 = 0x56;

fn ctrl() -> KeyModifiers {
    KeyModifiers {
        ctrl: true,
        ..Default::default()
    }
}

fn router() -> Router {
    let dictionary = concat!(
        "交易\tjiao yi\t5000\n中心\tzhong xin\t5000\n忠心\tzhong xin\t3000\n",
        "你好\tni hao\t9000\n",
    );
    let mut router = Router::new(
        Engine::new(Dictionary::parse(dictionary).unwrap()),
        RouterConfig::default(),
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router
}

#[test]
fn ctrl_v_holds_the_first_word_while_composing() {
    let mut router = router();
    assert_eq!(router.config.next_word, Some(KeyCombo::NEXT_WORD_DEFAULT));
    // 没在组句：交还应用（粘贴）
    assert_eq!(key(&mut router, V, None, ctrl()).0, KeyOutcome::Passthrough);

    compose(&mut router, "jiaoyizhongxin", KeyModifiers::default());
    let (outcome, commit, frame) = key(&mut router, V, None, ctrl());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_none());
    assert_eq!(router.engine.held_text(), "交易");
    assert_eq!(router.engine.composition().text(), "zhongxin");
    assert!(frame.candidates.items.iter().any(|c| c.text == "忠心"));
}

#[test]
fn ctrl_v_on_a_single_word_is_swallowed() {
    let mut router = router();
    compose(&mut router, "nihao", KeyModifiers::default());
    let (outcome, commit, _) = key(&mut router, V, None, ctrl());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_none());
    assert_eq!(router.engine.composition().text(), "nihao");
    assert_eq!(router.engine.held_text(), "");
}

#[test]
fn ctrl_letter_jumps_to_matching_syllable_and_unmatched_passes_through() {
    let mut r = router();
    compose(&mut r, "jiaoyizhongxin", KeyModifiers::default());
    // 按 z 跳到 zhong 之前，候选切到光标前的「交易」
    let (outcome, commit, frame) = key(&mut r, 0x5A, Some('z'), ctrl());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_none());
    assert_eq!(r.engine.composition().cursor(), 6);
    assert_eq!(frame.candidates.items[0].text, "交易");

    // 没匹配到音节（b）：交还应用、光标不动
    let (outcome, _, _) = key(&mut r, 0x42, Some('b'), ctrl());
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert_eq!(r.engine.composition().cursor(), 6);

    // 显式快捷键优先：Ctrl+D（单字模式）不落入字母跳转
    let mut r = router();
    compose(&mut r, "nihaodajia", KeyModifiers::default());
    let (outcome, _, _) = key(&mut r, 0x44, Some('d'), ctrl());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(r.engine.composition().single_chars());
    assert_eq!(r.engine.composition().cursor(), 10);

    // 关闭开关后一律交还应用，帧里的跳转首字母位图也为 0
    let mut r = router();
    r.config.syllable_jump = false;
    compose(&mut r, "jiaoyizhongxin", KeyModifiers::default());
    assert_eq!(r.current_frame().syllable_jump_mask, 0);
    let (outcome, _, _) = key(&mut r, 0x5A, Some('z'), ctrl());
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert_eq!(r.engine.composition().cursor(), 14);
}

#[test]
fn frame_carries_syllable_jump_mask_only_for_matching_initials() {
    let mut r = router();
    compose(&mut r, "jiaoyizhongxin", KeyModifiers::default());
    let bit = |c: char| 1u32 << (c as u8 - b'a');
    assert_eq!(
        r.current_frame().syllable_jump_mask,
        bit('j') | bit('y') | bit('z') | bit('x')
    );
    // 上屏清空后位图归零
    let (_, _, committed_frame) = key(&mut r, 0x20, Some(' '), KeyModifiers::default());
    assert_eq!(committed_frame.syllable_jump_mask, 0);
}

#[test]
fn ctrl_arrows_and_backspace_move_or_delete_by_syllable() {
    let mut router = router();
    compose(&mut router, "jiaoyizhongxin", KeyModifiers::default());
    assert_eq!(router.engine.composition().cursor(), 14);

    // Ctrl + ← 跳过 xin（3 字节）与 zhong（5 字节）
    assert_eq!(key(&mut router, 0x25, None, ctrl()).0, KeyOutcome::Consumed);
    assert_eq!(router.engine.composition().cursor(), 11);
    assert_eq!(key(&mut router, 0x25, None, ctrl()).0, KeyOutcome::Consumed);
    assert_eq!(router.engine.composition().cursor(), 6);

    // Ctrl + → 往右跳回 zhong 后面
    assert_eq!(key(&mut router, 0x27, None, ctrl()).0, KeyOutcome::Consumed);
    assert_eq!(router.engine.composition().cursor(), 11);

    // Ctrl + Backspace 删掉光标前一个音节（zhong）
    assert_eq!(key(&mut router, 0x08, None, ctrl()).0, KeyOutcome::Consumed);
    assert_eq!(router.engine.composition().text(), "jiaoyixin");
    assert_eq!(router.engine.composition().cursor(), 6);
}
