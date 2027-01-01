//! 重排回调与换位提示：按真实按键组句，直接交付重排，避免依赖模型文件和计时。

use crate::dispatch::{Composed, Router, RouterConfig};
use qingjian_core::{CustomPhrase, Engine};
use qingjian_dictionary::Dictionary;
use qingjian_platform::KeyCombo;
use qingjian_platform::protocol::{
    ClientMessage, Frame, KeyEvent, KeyModifiers, KeyOutcome, PROTOCOL_VERSION, ServerMessage,
    SessionId,
};

const SESSION: SessionId = SessionId(1);
const INPUT: &str = "yasiokuyu";
const LEAD: &str = "雅思哦苦于";
const TARGET: &str = "雅思口语";

fn press(router: &mut Router, event: KeyEvent) -> (KeyOutcome, Option<String>, Frame) {
    let Some(ServerMessage::KeyResult {
        outcome,
        commit,
        frame,
        ..
    }) = router.handle(ClientMessage::Key {
        session: SESSION,
        event,
    })
    else {
        panic!("没有收到按键结果");
    };
    (outcome, commit, frame)
}

fn composed() -> Router {
    let dict = Dictionary::parse("雅思哦苦于\tya si o ku yu\t9000\n").unwrap();
    let mut engine = Engine::new(dict);
    engine.set_extra_dictionaries(vec![
        Dictionary::parse("雅思口语\tya si kou yu\t100\n").unwrap(),
    ]);
    let mut router = Router::new(
        engine,
        RouterConfig {
            transpose_hint: true,
            cloud_slots: 1,
            ..RouterConfig::default()
        },
    );
    router.handle(ClientMessage::OpenSession {
        session: SESSION,
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    for c in INPUT.chars() {
        let event = KeyEvent::new(
            c.to_ascii_uppercase() as u32,
            Some(c),
            KeyModifiers::default(),
        );
        press(&mut router, event);
    }
    let frame = router.current_frame();
    assert_eq!(frame.candidates.items[0].text, LEAD);
    assert!(frame.visible_transpose_hint().is_some());
    router
}

fn accept() -> KeyEvent {
    let combo = KeyCombo::TRANSPOSE_HINT_DEFAULT;
    KeyEvent::new(combo.virtual_key(), None, combo.modifiers.into())
}

#[test]
fn rescoring_keeps_unrelated_lead_and_hint_with_separate_commit_keys() {
    for use_hint in [false, true] {
        let mut router = composed();
        router.requery_rescored();
        let frame = router.current_frame();
        assert_eq!(frame.candidates.items[0].text, LEAD);
        assert_eq!(
            frame.visible_transpose_hint().unwrap().label,
            "雅思口语 · Ctrl + Shift + J"
        );
        let event = if use_hint {
            accept()
        } else {
            KeyEvent::new(0x20, Some(' '), KeyModifiers::default())
        };
        let (outcome, commit, after) = press(&mut router, event);
        assert_eq!(outcome, KeyOutcome::Consumed);
        assert_eq!(
            commit.as_deref(),
            Some(if use_hint { TARGET } else { LEAD })
        );
        assert!(after.is_empty());
    }
}

#[test]
fn existing_target_suppresses_hint_on_initial_query_rescore_and_refresh() {
    let mut router = composed();
    router
        .engine
        .set_custom_phrases(vec![CustomPhrase::new(INPUT, TARGET)])
        .unwrap();
    router.requery_rescored();
    assert_eq!(router.current_frame().candidates.items[0].text, TARGET);
    assert!(router.current_frame().transpose_hint.is_none());
    router.refresh_transpose_hint();
    assert!(router.current_frame().transpose_hint.is_none());
    router.recompose();
    assert!(router.current_frame().transpose_hint.is_none());
    assert_eq!(press(&mut router, accept()).0, KeyOutcome::Passthrough);
}

#[test]
fn cloud_target_or_dismissal_survives_rescoring() {
    let mut router = composed();
    let Some(Composed::Candidates { layout, .. }) = &mut router.composed else {
        panic!("应有候选布局");
    };
    let mut word = layout.local()[0].clone();
    word.text = TARGET.to_owned();
    assert_eq!(layout.set_cloud(vec![word]), 1);
    router.requery_rescored();
    assert!(router.current_frame().transpose_hint.is_none());
    assert_eq!(press(&mut router, accept()).0, KeyOutcome::Passthrough);

    let mut router = composed();
    router.dismiss_transpose_hint();
    router.requery_rescored();
    assert!(router.current_frame().transpose_hint.is_none());
}

#[test]
fn cloud_sentence_yields_to_hint_and_dedicated_key_commits_target() {
    let mut router = composed();
    router.sentence = Some("雅思口语吗".to_owned());
    router.refresh_transpose_hint();
    let frame = router.current_frame();
    assert_eq!(
        frame.visible_transpose_hint().unwrap().label,
        "雅思口语 · Ctrl + Shift + J"
    );
    assert!(frame.sentence.is_none(), "换位提示优先，整句暂不随帧显示");
    let (_, commit, after) = press(&mut router, accept());
    assert_eq!(commit.as_deref(), Some(TARGET));
    assert!(after.is_empty());
}

#[test]
fn tab_pages_and_dismisses_hint_before_accepting_cloud_sentence() {
    let mut router = composed();
    router.sentence = Some("雅思口语吗".to_owned());
    router.refresh_transpose_hint();
    let tab = KeyEvent::new(0x09, None, KeyModifiers::default());
    let (_, commit, frame) = press(&mut router, tab.clone());
    assert!(commit.is_none(), "Tab 不能接受被换位提示遮住的整句");
    assert!(frame.transpose_hint.is_none());
    assert_eq!(frame.sentence.as_deref(), Some("雅思口语吗"));
    assert_eq!(router.engine.composition().text(), INPUT);
    let (_, commit, _) = press(&mut router, tab);
    assert_eq!(commit.as_deref(), Some("雅思口语吗"));
}
