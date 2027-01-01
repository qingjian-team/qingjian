//! 展开候选网格分批：全部候选都翻得到，取候选、收起、重输时下标不串批。

use std::collections::HashSet;

use bamboo_slip::{TouchEvent, TouchPhase};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;

use crate::panel::{ActivePanel, panel_body_contains};
use crate::session::InputSession;
use crate::{KeyAction, MobileKeyboard, ShellCommand, SurfaceMetrics, ThumbSide};

use super::{find_key_center, tap_at};

/// 有 `count` 个字读 bi 的引擎。
fn engine(count: u32) -> Engine {
    let lines: String = (0..count)
        .map(|i| {
            let ch = char::from_u32(0x4E00 + i).unwrap();
            format!("{ch}\tbi\t{}\n", 2000 - i)
        })
        .collect();
    Engine::new(Dictionary::parse(&lines).unwrap())
}

/// 打了 `bi` 的会话。
fn session(count: u32) -> InputSession {
    let mut session = InputSession::new(engine(count));
    let _ = session.push_letter('b', false);
    let _ = session.push_letter('i', false);
    session
}

fn words(session: &InputSession) -> Vec<String> {
    session
        .candidates()
        .iter()
        .map(|c| c.word.clone())
        .collect()
}

#[test]
fn every_char_is_reachable_and_turning_back_shows_the_same_batch() {
    let mut session = session(700);
    let mut batches = vec![words(&session)];
    while session.turn_candidate_batch(true) {
        batches.push(words(&session));
    }
    assert_eq!(batches.len(), 700usize.div_ceil(60));
    assert!(batches.iter().all(|batch| batch.len() <= 60));
    let all: Vec<&String> = batches.iter().flatten().collect();
    assert_eq!(all.len(), 700);
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), 700);

    for batch in batches.iter().rev().skip(1) {
        assert!(session.turn_candidate_batch(false));
        assert_eq!(&words(&session), batch);
    }
    assert!(!session.turn_candidate_batch(false));
}

#[test]
fn a_single_batch_has_no_pager() {
    let mut session = session(60);
    assert!(session.candidate_batch().is_none());
    assert!(!session.turn_candidate_batch(true));
}

#[test]
fn selecting_in_a_later_batch_commits_the_shown_word() {
    let mut session = session(130);
    assert!(session.turn_candidate_batch(true));
    let shown = words(&session)[1].clone();
    assert_eq!(
        session.select_candidate(1),
        vec![ShellCommand::CommitText(shown)]
    );
    assert!(!session.is_composing());
}

#[test]
fn typing_or_resetting_returns_to_the_first_batch() {
    let mut session = session(130);
    let first = words(&session);
    assert!(session.turn_candidate_batch(true));
    assert!(session.reset_candidate_batch());
    assert_eq!(words(&session), first);

    assert!(session.turn_candidate_batch(true));
    let _ = session.push_letter('a', false);
    assert_eq!(session.candidate_batch().map_or(0, |batch| batch.index), 0);
}

fn keyboard_with_candidates() -> MobileKeyboard {
    let mut keyboard =
        MobileKeyboard::from_engine(engine(130), SurfaceMetrics::default(), false).unwrap();
    for (id, letter) in [(1, 'b'), (2, 'i')] {
        let (x, y) = find_key_center(
            &keyboard,
            |action| matches!(action, KeyAction::Letter { ch, .. } if *ch == letter),
        );
        let _ = tap_at(&mut keyboard, id, x, y, id * 100);
    }
    keyboard
}

#[test]
fn dragging_the_outer_candidate_column_scrolls_without_selecting() {
    for side in [ThumbSide::Left, ThumbSide::None, ThumbSide::Right] {
        let mut kb = keyboard_with_candidates();
        kb.set_thumb_side(side);
        kb.set_panel(ActivePanel::candidate_grid());
        kb.render().unwrap();

        let (width, height) = kb.size();
        let width = width as f32;
        let (x, side_x) = if side == ThumbSide::Left {
            (width - 1.0, 1.0)
        } else {
            (1.0, width - 1.0)
        };
        let start = height as f32 * 0.75;
        let end = height as f32 * 0.4;
        let touch = |phase, y, time_ms| TouchEvent {
            id: 3,
            phase,
            x,
            y,
            time_ms,
        };
        kb.on_touch(touch(TouchPhase::Down, start, 300));
        kb.on_touch(touch(TouchPhase::Move, end, 400));
        let up = kb.on_touch(touch(TouchPhase::Up, end, 420));
        assert!(up.commands.is_empty(), "{side:?} 滑动时误选了候选词");
        assert!(matches!(
            kb.active_panel(),
            ActivePanel::CandidateGrid { scroll_y, .. } if *scroll_y > 0.0
        ));
        assert!(
            !panel_body_contains(kb.layout(), kb.active_panel(), side_x, start),
            "{side:?} 操作列不应参与滚动"
        );
    }
}

#[test]
fn tapping_the_pager_turns_batches_and_closing_the_grid_goes_back() {
    let mut keyboard = keyboard_with_candidates();
    let first = words(keyboard.session());

    keyboard.set_panel(ActivePanel::CandidateGrid {
        scroll_y: f32::MAX,
        max_scroll_y: 0.0,
    });
    let _ = keyboard.render();
    let nodes = keyboard.accessibility_nodes();
    assert!(nodes.iter().all(|node| node.label != "上一批"));
    let next = nodes.iter().find(|node| node.label == "下一批").unwrap();
    let (x, y) = (next.x + next.width * 0.5, next.y + next.height * 0.5);
    let _ = tap_at(&mut keyboard, 3, x, y, 400);
    assert_eq!(
        keyboard.session().candidate_batch().map(|b| b.index),
        Some(1)
    );
    assert!(matches!(
        keyboard.active_panel(),
        ActivePanel::CandidateGrid { scroll_y, .. } if *scroll_y == 0.0
    ));

    keyboard.close_panel();
    assert_eq!(words(keyboard.session()), first);
}
