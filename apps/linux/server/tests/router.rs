//! Linux 输入行为与会话隔离回归测试。
use qingjian_core::{CustomPhrase, Engine, Learner};
use qingjian_dictionary::Dictionary;
use qingjian_learning::FrequencyLearner;
use qingjian_linux_server::{Router, RouterConfig};
use qingjian_platform::protocol::{
    ClientMessage, Frame, KeyEvent, KeyModifiers, KeyOutcome, PROTOCOL_VERSION, ServerMessage,
    SessionId,
};

fn router() -> Router {
    let dictionary = Dictionary::parse(
        "你好\tni hao\t100\n开发\tkai fa\t90\n你\tni\t80\n好\thao\t80\n泥\tni\t70\n拟\tni\t60\n",
    )
    .unwrap();
    Router::new(Engine::new(dictionary), RouterConfig::default())
}
fn open(router: &mut Router, id: u64, private: bool) {
    router.handle(ClientMessage::OpenSession {
        session: SessionId(id),
        app: Some("test".into()),
        protocol: PROTOCOL_VERSION,
    });
    router.handle(ClientMessage::Privacy {
        session: SessionId(id),
        private,
    });
}
fn key(
    router: &mut Router,
    id: u64,
    code: u32,
    character: Option<char>,
) -> (KeyOutcome, Option<String>, Frame) {
    key_with(router, id, code, character, KeyModifiers::default())
}
fn key_with(
    router: &mut Router,
    id: u64,
    code: u32,
    character: Option<char>,
    modifiers: KeyModifiers,
) -> (KeyOutcome, Option<String>, Frame) {
    match router
        .handle(ClientMessage::Key {
            session: SessionId(id),
            event: KeyEvent::new(code, character, modifiers),
        })
        .unwrap()
    {
        ServerMessage::KeyResult {
            outcome,
            commit,
            frame,
            ..
        } => (outcome, commit, frame),
        _ => panic!("key result"),
    }
}
fn type_text(router: &mut Router, id: u64, text: &str) -> Frame {
    let mut frame = Frame::default();
    for c in text.chars() {
        frame = key(router, id, c as u32, Some(c)).2;
    }
    frame
}
fn preedit(frame: &Frame) -> String {
    frame.preedit.iter().map(|s| s.text.as_str()).collect()
}
#[test]
fn independent_contexts_keep_composition_navigation_and_privacy() {
    let mut router = router();
    open(&mut router, 1, false);
    open(&mut router, 2, true);
    type_text(&mut router, 1, "ni");
    let highlighted = key(&mut router, 1, 0x28, None).2.highlight;
    type_text(&mut router, 2, "kai");
    assert!(router.is_private());
    let frame = key(&mut router, 1, 0, None).2;
    assert_eq!(preedit(&frame), "ni");
    assert_eq!(frame.highlight, highlighted);
    assert!(!router.is_private());
    assert!(
        matches!(router.handle(ClientMessage::Commit { session: SessionId(2) }), Some(ServerMessage::Committed { text: Some(text), .. }) if text == "kai")
    );
    assert_eq!(preedit(&key(&mut router, 1, 0, None).2), "ni");
    router.handle(ClientMessage::CloseSession {
        session: SessionId(2),
    });
    assert_eq!(preedit(&key(&mut router, 1, 0, None).2), "ni");
}
#[test]
fn editing_commit_escape_and_punctuation() {
    let mut router = router();
    open(&mut router, 1, false);
    let frame = type_text(&mut router, 1, "nihao");
    assert_eq!(frame.candidates.items[0].text, "你好");
    assert_eq!(
        key(&mut router, 1, 0x20, Some(' ')).1.as_deref(),
        Some("你好")
    );
    assert_eq!(key(&mut router, 1, 0, Some(',')).1.as_deref(), Some("，"));
    type_text(&mut router, 1, "nihao");
    key(&mut router, 1, 0x24, None);
    assert_eq!(
        preedit(&key(&mut router, 1, 0x2e, None).2).replace('\'', ""),
        "ihao"
    );
    assert!(key(&mut router, 1, 0x1b, None).2.is_empty());
    assert_eq!(key(&mut router, 1, 0x08, None).0, KeyOutcome::Passthrough);
    type_text(&mut router, 1, "kaifa");
    assert_eq!(key(&mut router, 1, 0x0d, None).1.as_deref(), Some("kaifa"));
}
#[test]
fn sessions_share_one_persistent_learner_and_private_input_does_not_write() {
    let directory = std::env::temp_dir().join(format!("qingjian-learning-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("user.tsv");
    let engine = Engine::new(Dictionary::parse("你好\tni hao\t100\n开发\tkai fa\t100\n").unwrap())
        .with_learner(Box::new(FrequencyLearner::from_path(&path).unwrap()));
    let mut router = Router::new(engine, RouterConfig::default());
    open(&mut router, 1, false);
    open(&mut router, 2, false);
    open(&mut router, 3, true);
    type_text(&mut router, 1, "nihao");
    key(&mut router, 1, 0x20, Some(' '));
    type_text(&mut router, 2, "kaifa");
    key(&mut router, 2, 0x20, Some(' '));
    type_text(&mut router, 3, "nihao");
    key(&mut router, 3, 0x20, Some(' '));
    router.flush_learning();
    let saved = FrequencyLearner::from_path(&path).unwrap();
    assert_eq!(saved.weight("你好"), 1);
    assert_eq!(saved.weight("开发"), 1);
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn handshake_mismatch_and_unknown_session_do_not_change_state() {
    let mut router = router();
    open(&mut router, 1, false);
    type_text(&mut router, 1, "ni");
    router.handle(ClientMessage::OpenSession {
        session: SessionId(2),
        app: None,
        protocol: 0,
    });
    assert_eq!(router.session_count(), 1);
    assert!(
        router
            .handle(ClientMessage::Commit {
                session: SessionId(2)
            })
            .is_none()
    );
    assert_eq!(preedit(&key(&mut router, 1, 0, None).2), "ni");
}

#[test]
fn heavier_custom_phrase_takes_the_first_slot() {
    let mut engine = Engine::new(Dictionary::parse("你\tni\t100\n").unwrap());
    engine
        .set_custom_phrases(vec![
            CustomPhrase {
                weight: 1,
                ..CustomPhrase::new("qq", "轻")
            },
            CustomPhrase {
                weight: 9,
                ..CustomPhrase::new("qq", "重")
            },
        ])
        .unwrap();
    let mut router = Router::new(
        engine,
        RouterConfig {
            page_size: 5,
            ..RouterConfig::default()
        },
    );
    open(&mut router, 1, false);
    let frame = type_text(&mut router, 1, "qq");
    assert_eq!(frame.candidates.items[0].text, "重");
    assert_eq!(frame.candidates.items[1].text, "轻");
    assert_eq!(
        key(&mut router, 1, b'2' as u32, Some('2')).1.as_deref(),
        Some("轻")
    );
}

/// v 模式里数字属于输入内容，选候选走 Ctrl + 数字；这条分派在中英文分派之前，
/// 中文模式才走得到，平时（不在 v 模式）的 Ctrl + 数字仍交还应用。
#[test]
fn ctrl_digit_selects_candidates_only_in_expression_mode() {
    // 译词键按 Linux 缺省（Alt）配死：在别的宿主上跑也走同一条路
    let alt = KeyModifiers {
        alt: true,
        ..KeyModifiers::default()
    };
    let config = RouterConfig {
        translation_keys: (alt, KeyModifiers { shift: true, ..alt }),
        ..RouterConfig::default()
    };
    let mut router = Router::new(
        Engine::new(Dictionary::parse("你好\tni hao\t100\n").unwrap()),
        config,
    );
    open(&mut router, 1, false);
    let ctrl = KeyModifiers {
        ctrl: true,
        ..KeyModifiers::default()
    };

    // 中文模式下的 v 模式：Ctrl + 2 选第 2 个候选（`1+2=3`）
    let frame = type_text(&mut router, 1, "v1+2");
    assert_eq!(frame.candidates.items[0].text, "3");
    let (outcome, commit, _) = key_with(&mut router, 1, b'2' as u32, Some('2'), ctrl);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert_eq!(commit.as_deref(), Some("1+2=3"));

    // 不按 Ctrl 的数字仍是算式的一部分
    type_text(&mut router, 1, "v1+2");
    let frame = type_text(&mut router, 1, "3");
    assert_eq!(preedit(&frame), "v1+23");
    key(&mut router, 1, 0x1b, None);

    // 不在 v 模式：Ctrl + 数字不是选词，交给应用（Linux 的译词键是 Alt）
    type_text(&mut router, 1, "ni");
    let (outcome, commit, _) = key_with(&mut router, 1, b'2' as u32, Some('2'), ctrl);
    assert_eq!(outcome, KeyOutcome::Passthrough);
    assert!(commit.is_none());
}
