//! 五笔词语联想的请求、回执、翻页与上屏闭环。

use qingjian_core::{CodeScheme, Engine};
use qingjian_dictionary::{CodeTable, Dictionary};
use qingjian_platform::protocol::CandidateHit;

use crate::support::{
    ClientMessage, KeyEvent, KeyOutcome, RecordingCandidates, Router, RouterConfig, SESSION,
    ServerMessage, SessionId, candidate_texts, digit, open_session, press, rect, type_letters,
};

fn router() -> Router {
    let table = CodeTable::parse(
        "中国\tkhlg\t100\n中国人\tklww\t90\n中国话\tklyt\t80\n中国队\tklbw\t70\n中国人民解放军\tklwp\t60\n人们\twwwu\t50\n",
    ).unwrap();
    let mut scheme = CodeScheme::new("wubi", table);
    scheme.code_length = 4;
    scheme.auto_commit = true;
    let mut engine = Engine::new(Dictionary::default());
    engine.set_code_scheme(Some(scheme));
    engine.set_phonetic(false);
    let mut router = Router::new(
        engine,
        RouterConfig {
            page_size: 2,
            ..RouterConfig::default()
        },
    );
    open_session(&mut router, SESSION, None);
    router
}

fn acknowledge(router: &mut Router, request: u64, anchored: bool) {
    assert!(
        router
            .handle(ClientMessage::AssociationApplied {
                session: SESSION,
                request,
                anchored,
            })
            .is_none()
    );
}

fn poll(router: &mut Router) -> qingjian_platform::protocol::Frame {
    match router.handle(ClientMessage::Poll { session: SESSION }) {
        Some(ServerMessage::Update { frame, .. }) => frame,
        other => panic!("expected update: {other:?}"),
    }
}

#[test]
fn waits_for_each_commit_and_rejects_a_stale_page_click() {
    let mut router = router();
    let (_, commit, frame) = type_letters(&mut router, "khlg");
    assert_eq!(commit.as_deref(), Some("中国"));
    let seed = frame.association.expect("seed request");
    assert_eq!(seed.anchor, None);
    assert!(frame.candidates.items.is_empty());
    acknowledge(&mut router, seed.request + 1, true);
    assert!(poll(&mut router).candidates.items.is_empty());
    acknowledge(&mut router, seed.request, true);
    let frame = poll(&mut router);
    assert_eq!(candidate_texts(&frame), ["中国人", "中国话"]);
    assert_eq!(frame.candidates.items[0].aux_code.as_deref(), Some("klww"));
    assert_eq!(frame.page_count, 2);
    let next = KeyEvent::new(0x22, None, Default::default());
    let (_, _, page) = press(&mut router, next);
    assert_eq!(page.page, 1);
    router.handle(ClientMessage::CandidateHit {
        session: SESSION,
        hit: CandidateHit::AssociationCandidate {
            batch: seed.request,
            page: 0,
            offset: 0,
        },
    });
    assert_eq!(poll(&mut router).page, 1);
    let (_, suffix, pending) = press(&mut router, digit(1));
    assert_eq!(suffix.as_deref(), Some("队"));
    let completion = pending.association.expect("suffix request");
    assert_eq!(completion.anchor, Some(seed.request));
    acknowledge(&mut router, completion.request, true);
    assert!(poll(&mut router).candidates.items.is_empty());
}

#[test]
fn failed_seed_and_intervening_input_cancel_the_batch() {
    let mut router = router();
    let (_, _, frame) = type_letters(&mut router, "khlg");
    let seed = frame.association.unwrap();
    acknowledge(&mut router, seed.request, false);
    assert!(poll(&mut router).candidates.items.is_empty());

    let (_, _, frame) = type_letters(&mut router, "khlg");
    let seed = frame.association.unwrap();
    press(&mut router, crate::support::letter('g'));
    acknowledge(&mut router, seed.request, true);
    assert!(!poll(&mut router).is_code_follow_up());
}

#[test]
fn selected_suffix_can_start_another_batch() {
    let mut router = router();
    let (_, _, frame) = type_letters(&mut router, "khlg");
    let seed = frame.association.unwrap();
    acknowledge(&mut router, seed.request, true);
    let (_, suffix, frame) = press(&mut router, digit(1));
    assert_eq!(suffix.as_deref(), Some("人"));
    let request = frame.association.unwrap();
    acknowledge(&mut router, request.request, true);
    assert_eq!(candidate_texts(&poll(&mut router)), ["人们"]);
}

#[test]
fn positioned_window_and_mouse_click_follow_the_acknowledged_batch() {
    let mut router = router();
    let sink = RecordingCandidates::default();
    router.set_candidate_sink(Box::new(sink.clone()));
    let (_, _, frame) = type_letters(&mut router, "khlg");
    let seed = frame.association.unwrap();
    router.handle(ClientMessage::PositionCandidates {
        session: SESSION,
        rect: rect(),
    });
    acknowledge(&mut router, seed.request, true);
    let shown = poll(&mut router);
    assert_eq!(
        candidate_texts(sink.0.lock().unwrap().last().unwrap()),
        ["中国人", "中国话"]
    );
    let batch = shown.association_batch.unwrap();
    router.handle(ClientMessage::CandidateHit {
        session: SESSION,
        hit: CandidateHit::AssociationCandidate {
            batch,
            page: 0,
            offset: 0,
        },
    });
    match router.handle(ClientMessage::Poll { session: SESSION }) {
        Some(ServerMessage::Update { commit, frame, .. }) => {
            assert_eq!(commit.as_deref(), Some("人"));
            assert_eq!(frame.association.unwrap().anchor, Some(seed.request));
        }
        other => panic!("expected update: {other:?}"),
    }
}

#[test]
fn stale_click_is_rejected_after_returning_to_the_original_page() {
    let mut router = router();
    let (_, _, frame) = type_letters(&mut router, "khlg");
    let seed = frame.association.unwrap();
    acknowledge(&mut router, seed.request, true);
    let original = poll(&mut router).association_batch.unwrap();
    press(&mut router, KeyEvent::new(0x22, None, Default::default()));
    let (_, _, current) = press(&mut router, KeyEvent::new(0x21, None, Default::default()));
    assert_ne!(current.association_batch, Some(original));
    router.handle(ClientMessage::CandidateHit {
        session: SESSION,
        hit: CandidateHit::AssociationCandidate {
            batch: original,
            page: 0,
            offset: 0,
        },
    });
    assert_eq!(candidate_texts(&poll(&mut router)), ["中国人", "中国话"]);
}

#[test]
fn association_closes_when_privacy_or_focus_changes() {
    let mut private_router = router();
    let seed = type_letters(&mut private_router, "khlg")
        .2
        .association
        .unwrap();
    acknowledge(&mut private_router, seed.request, true);
    private_router.handle(ClientMessage::Privacy {
        session: SESSION,
        private: true,
    });
    assert!(poll(&mut private_router).candidates.items.is_empty());
    assert!(press(&mut private_router, digit(1)).1.is_none());

    let mut focus_router = router();
    let seed = type_letters(&mut focus_router, "khlg")
        .2
        .association
        .unwrap();
    acknowledge(&mut focus_router, seed.request, true);
    let other = SessionId(2);
    open_session(&mut focus_router, other, None);
    let (_, commit, frame) = crate::support::key_result(focus_router.handle(ClientMessage::Key {
        session: other,
        event: digit(1),
    }));
    assert!(commit.is_none() && frame.candidates.items.is_empty());
}

#[test]
fn repeated_space_does_not_select_an_association() {
    let mut router = router();
    let seed = type_letters(&mut router, "khlg").2.association.unwrap();
    acknowledge(&mut router, seed.request, true);
    let space = KeyEvent::new(0x20, Some(' '), Default::default());
    let (outcome, commit, frame) = press(&mut router, space.with_repeat(true));
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_none() && frame.is_code_follow_up());
    let (_, commit, frame) = press(&mut router, space);
    assert_eq!(commit.as_deref(), Some("人"));
    assert_eq!(frame.association.unwrap().anchor, Some(seed.request));
}
