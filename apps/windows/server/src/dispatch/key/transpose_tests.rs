//! 相邻换位提示在 Windows 服务端的生命周期：专用键上屏、默认键不变、导航即收起。

use super::tests::{compose, key};
use crate::dispatch::{Router, RouterConfig};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;
use qingjian_platform::KeyCombo;
use qingjian_platform::protocol::{
    ClientMessage, KeyModifiers, KeyOutcome, PROTOCOL_VERSION, SessionId,
};

const TARGET: &str = "雅思口语\tya si kou yu\t100\n";

fn hint_router(enabled: bool) -> Router {
    let mut engine = Engine::new(Dictionary::parse("无\twu\t10\n关\tguan\t10\n").unwrap());
    engine.set_extra_dictionaries(vec![Dictionary::parse(TARGET).unwrap()]);
    let mut router = Router::new(
        engine,
        RouterConfig {
            transpose_hint: enabled,
            ..RouterConfig::default()
        },
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router
}

fn chord() -> KeyModifiers {
    KeyModifiers {
        ctrl: true,
        shift: true,
        ..KeyModifiers::default()
    }
}

fn shown(router: &mut Router) -> qingjian_platform::protocol::Frame {
    compose(router, "yasiokuyu", KeyModifiers::default());
    router.current_frame()
}

#[test]
fn dedicated_key_commits_hint_as_a_normal_chinese_candidate() {
    let mut router = hint_router(true);
    let frame = shown(&mut router);
    assert!(frame.candidates.items.is_empty());
    let hint = frame.transpose_hint.expect("提示应随帧下发");
    assert_eq!(hint.label, "雅思口语 · Ctrl + Shift + J");
    assert_eq!(hint.key, KeyCombo::TRANSPOSE_HINT_DEFAULT);
    let keycode = hint.key.virtual_key();
    let (outcome, commit, after) = key(&mut router, keycode, None, chord());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(commit.as_deref(), Some("雅思口语"));
    assert!(router.engine.composition().is_empty());
    assert!(after.transpose_hint.is_none());
}

#[test]
fn symbol_panel_and_transpose_hint_take_turns_in_one_session() {
    let mut router = hint_router(true);
    router.config.symbol_panel = Some(KeyCombo::SYMBOL_PANEL_DEFAULT);
    let panel = KeyCombo::SYMBOL_PANEL_DEFAULT.virtual_key();
    let accept = KeyCombo::TRANSPOSE_HINT_DEFAULT.virtual_key();
    assert!(shown(&mut router).transpose_hint.is_some());
    let (outcome, commit, frame) = key(&mut router, panel, None, chord());
    assert_eq!((outcome, commit), (KeyOutcome::Passthrough, None));
    assert!(!frame.symbol_panel && frame.transpose_hint.is_some());
    let (_, commit, frame) = key(&mut router, accept, None, chord());
    assert_eq!(commit.as_deref(), Some("雅思口语"));
    assert!(frame.is_empty());
    let (outcome, commit, frame) = key(&mut router, panel, None, chord());
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert!(frame.symbol_panel && frame.transpose_hint.is_none());
}

#[test]
fn disabled_feature_has_no_hint_and_the_key_passes_through() {
    let mut router = hint_router(false);
    let frame = shown(&mut router);
    assert!(frame.transpose_hint.is_none());
    let (outcome, commit, _) = key(
        &mut router,
        KeyCombo::TRANSPOSE_HINT_DEFAULT.virtual_key(),
        None,
        chord(),
    );
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert!(commit.is_none());
    assert_eq!(router.engine.composition().text(), "yasiokuyu");
}

#[test]
fn tab_space_and_enter_keep_their_original_behaviour() {
    // Tab：无整句补全仍只是翻页，不采用提示；提示随导航收起。
    let mut router = hint_router(true);
    shown(&mut router);
    let (outcome, commit, frame) = key(&mut router, 0x09, None, KeyModifiers::default());
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_none());
    assert!(frame.transpose_hint.is_none());
    assert_eq!(router.engine.composition().text(), "yasiokuyu");

    // 空格 / 回车：没有候选时仍原样上屏，与新键无关。
    for (code, character) in [(0x20, Some(' ')), (0x0D, Some('\r'))] {
        let mut router = hint_router(true);
        shown(&mut router);
        let (_, commit, frame) = key(&mut router, code, character, KeyModifiers::default());
        assert_eq!(commit.as_deref(), Some("yasiokuyu"));
        assert!(frame.transpose_hint.is_none());
    }
}

#[test]
fn workspace_key_can_change_and_a_nonmatching_key_keeps_the_hint() {
    let mut router = hint_router(true);
    let custom = KeyCombo {
        key: 'k',
        ..KeyCombo::TRANSPOSE_HINT_DEFAULT
    };
    router.config.accept_transpose_hint = Some(custom);
    let frame = shown(&mut router);
    assert_eq!(
        frame.transpose_hint.as_ref().map(|hint| hint.key),
        Some(custom)
    );
    assert_eq!(
        frame
            .transpose_hint
            .as_ref()
            .map(|hint| hint.label.as_str()),
        Some("雅思口语 · Ctrl + Shift + K")
    );
    let (outcome, commit, frame) = key(
        &mut router,
        KeyCombo::TRANSPOSE_HINT_DEFAULT.virtual_key(),
        None,
        chord(),
    );
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert!(commit.is_none());
    assert!(frame.transpose_hint.is_some(), "没按中的键不应收起提示");
    let (_, commit, frame) = key(&mut router, custom.virtual_key(), None, chord());
    assert_eq!(commit.as_deref(), Some("雅思口语"));
    assert!(frame.transpose_hint.is_none());
}

#[test]
fn navigation_and_cloud_completion_suppress_the_hint() {
    for (code, character) in [(0x26, None), (0x28, None), (0xDB, Some(']')), (0x25, None)] {
        let mut router = hint_router(true);
        assert!(shown(&mut router).transpose_hint.is_some());
        let (_, _, frame) = key(&mut router, code, character, KeyModifiers::default());
        assert!(frame.transpose_hint.is_none(), "key {code:#x}");
        assert_eq!(router.engine.composition().text(), "yasiokuyu");
        // 配置或词库随后热加载重算，也不能把导航收起的提示叫回来。
        router.refresh_transpose_hint();
        assert!(router.current_frame().transpose_hint.is_none());
    }

    let mut router = hint_router(true);
    shown(&mut router);
    router.sentence = Some("雅思口语吗".to_owned());
    let frame = router.current_frame();
    assert!(frame.sentence.is_some());
    assert!(frame.transpose_hint.is_none());
    // 提示被整句补全遮住时，专用键也不能把看不见的提示词上屏。
    let (outcome, commit, frame) = key(
        &mut router,
        KeyCombo::TRANSPOSE_HINT_DEFAULT.virtual_key(),
        None,
        chord(),
    );
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert!(commit.is_none());
    assert!(frame.sentence.is_some());
    assert_eq!(router.engine.composition().text(), "yasiokuyu");
    // 热加载关掉开关：重算后下一帧就不再带提示。
    router.sentence = None;
    router.config.transpose_hint = false;
    router.refresh_transpose_hint();
    assert!(router.current_frame().transpose_hint.is_none());
}
