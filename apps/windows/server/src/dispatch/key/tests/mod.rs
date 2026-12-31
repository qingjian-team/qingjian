//! Tab 与分页的三端约定；直接注入整句补全状态，不接云服务。
use crate::dispatch::{Router, RouterConfig};
use qingjian_core::{CustomPhrase, Engine, ModeKeys};
use qingjian_dictionary::{Dictionary, WordList};
use qingjian_platform::AppsConfig;
use qingjian_platform::protocol::{
    ClientMessage, Frame, KeyEvent, KeyModifiers, KeyOutcome, PROTOCOL_VERSION, ServerMessage,
    SessionId,
};

pub(super) fn router(size: usize) -> Router {
    let mut engine = Engine::new(Dictionary::parse("你\tni\t100\n").unwrap()).with_english(
        WordList::parse("hello\thello\t100\nhelp\thelp\t90\nheld\theld\t80\n").unwrap(),
    );
    engine
        .set_custom_phrases(
            (1..=9)
                .map(|n| CustomPhrase::new("qq", &format!("第{n}项")))
                .collect(),
        )
        .unwrap();
    let mut router = Router::new(
        engine,
        RouterConfig {
            page_size: size,
            apps: AppsConfig::with_english_candidates_on(&["*"]),
            ..Default::default()
        },
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router
}

#[test]
fn vietnamese_mode_composes_with_conversion_and_raw_candidates() {
    let mut router = router(9);
    let session = SessionId(1);
    let modifiers = KeyModifiers {
        vietnamese_mode: true,
        ..KeyModifiers::default()
    };
    for c in "tieengs".chars() {
        let message = router.handle(ClientMessage::Key {
            session,
            event: KeyEvent::new(c.to_ascii_uppercase() as u32, Some(c), modifiers),
        });
        let Some(ServerMessage::KeyResult { frame, commit, .. }) = message else {
            panic!("expected key result");
        };
        assert!(commit.is_none());
        assert!(!frame.candidates.items.is_empty());
    }
    assert_eq!(
        router
            .current_frame()
            .preedit
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<String>(),
        "tiếng"
    );
    assert_eq!(
        router
            .current_frame()
            .candidates
            .items
            .iter()
            .map(|candidate| candidate.text.as_str())
            .collect::<Vec<_>>(),
        vec!["tiếng", "tieengs"]
    );
    let message = router.handle(ClientMessage::Key {
        session,
        event: KeyEvent::new(0x20, Some(' '), modifiers),
    });
    let Some(ServerMessage::KeyResult { commit, frame, .. }) = message else {
        panic!("expected key result");
    };
    assert!(commit.is_none());
    assert_eq!(
        frame
            .preedit
            .iter()
            .map(|segment| segment.text.as_str())
            .collect::<String>(),
        "tiếng "
    );
    assert!(frame.candidates.items.is_empty());

    let message = router.handle(ClientMessage::Key {
        session,
        event: KeyEvent::new(0x0D, Some('\r'), modifiers),
    });
    let Some(ServerMessage::KeyResult { commit, frame, .. }) = message else {
        panic!("expected key result");
    };
    assert_eq!(commit.as_deref(), Some("tiếng "));
    assert!(frame.is_empty());
}
pub(super) fn key(
    router: &mut Router,
    code: u32,
    character: Option<char>,
    modifiers: KeyModifiers,
) -> (KeyOutcome, Option<String>, Frame) {
    match router
        .handle(ClientMessage::Key {
            session: SessionId(1),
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
pub(super) fn compose(router: &mut Router, text: &str, modifiers: KeyModifiers) {
    for c in text.chars() {
        key(router, c as u32, Some(c), modifiers);
    }
}

/// 翻页键里的逗号 / 句号先照常翻页；若下一键继续打拼音而不是选词，就把标点补进组句
///（`ceshi.ceshi`，与 Windows 原生拼音一致），进入英文直输段后整段原样上屏。
#[test]
fn page_key_punctuation_stays_inline_when_composition_continues() {
    let mut router = router(9);
    router.config.page_keys = (',', '.');
    router.config.page_punct_inline = true;
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    let (outcome, commit, _) = key(&mut router, 0xBE, Some('.'), normal);
    assert_eq!(outcome, KeyOutcome::Consumed);
    assert!(commit.is_none());
    compose(&mut router, "hao", normal);
    let frame = router.current_frame();
    let preedit: String = frame
        .preedit
        .iter()
        .map(|segment| segment.text.as_str())
        .collect();
    assert_eq!(preedit, "ni.hao");
    assert_eq!(frame.candidates.items.len(), 1);
    assert_eq!(frame.candidates.items[0].text, "ni.hao");
    let (_, commit, frame) = key(&mut router, 0x20, Some(' '), normal);
    assert_eq!(commit.as_deref(), Some("ni.hao "));
    assert!(frame.is_empty());
}

/// 翻页后用数字选页上的候选时，刚才的标点只是翻页键，不留在组句里。
#[test]
fn page_key_punctuation_only_pages_when_a_candidate_is_picked() {
    let engine = Engine::new(
        Dictionary::parse("你\tni\t100\n呢\tni\t90\n泥\tni\t80\n逆\tni\t70\n").unwrap(),
    );
    let mut router = Router::new(
        engine,
        RouterConfig {
            page_size: 2,
            page_keys: (',', '.'),
            ..Default::default()
        },
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    router.config.page_punct_inline = true;
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    let (_, commit, frame) = key(&mut router, 0xBE, Some('.'), normal);
    assert!(commit.is_none());
    assert_eq!(frame.page, 1);
    let (_, commit, frame) = key(&mut router, 0x31, Some('1'), normal);
    assert_eq!(commit.as_deref(), Some("泥"));
    let preedit: String = frame
        .preedit
        .iter()
        .map(|segment| segment.text.as_str())
        .collect();
    assert!(!preedit.contains('.'));
    assert!(frame.candidates.items.is_empty());
}

/// `[general] page_punct_inline` 缺省关：翻页键继续输入也不会把标点补进组句，保持原有翻页行为。
#[test]
fn page_key_punctuation_defaults_off() {
    let mut router = router(9);
    router.config.page_keys = (',', '.');
    assert!(!router.config.page_punct_inline);
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    key(&mut router, 0xBE, Some('.'), normal);
    compose(&mut router, "hao", normal);
    let preedit: String = router
        .current_frame()
        .preedit
        .iter()
        .map(|segment| segment.text.as_str())
        .collect();
    assert_eq!(preedit, "ni'hao");
}

#[test]
fn tab_and_backtab_page_boundaries_and_current_page_selection() {
    for size in [1, 4, 5, 9] {
        let mut router = router(size);
        let normal = KeyModifiers::default();
        let shift = KeyModifiers {
            shift: true,
            ..normal
        };
        assert_eq!(key(&mut router, 9, None, normal).0, KeyOutcome::Passthrough);
        assert_eq!(key(&mut router, 9, None, shift).0, KeyOutcome::Passthrough);
        compose(&mut router, "qq", normal);
        assert_eq!(key(&mut router, 9, None, shift).2.page, 0);
        let last = 9_usize.div_ceil(size) - 1;
        for page in 1..=last {
            let result = key(&mut router, 9, None, normal);
            assert_eq!(result.0, KeyOutcome::Consumed);
            assert_eq!((result.2.page, result.2.highlight), (page, 0));
        }
        let frame = key(&mut router, 9, None, normal).2;
        assert_eq!(frame.page, last);
        let expected = frame.candidates.items[0].text.clone();
        assert_eq!(
            key(&mut router, b'1' as u32, Some('1'), normal).1,
            Some(expected)
        );
        compose(&mut router, "qq", normal);
        key(&mut router, 0x22, None, normal);
        assert_eq!(key(&mut router, 9, None, shift).2.page, 0);
        assert_eq!(key(&mut router, 0x21, None, normal).2.page, 0);
    }
}
/// #250：候选窗上滚轮翻页、点翻页箭头，和翻页键一样到头就停。
#[test]
fn wheel_and_page_arrows_turn_pages_like_page_keys() {
    use crate::dispatch::CandidateMouse;

    let mut router = router(4);
    let normal = KeyModifiers::default();
    router.handle_candidate_mouse(CandidateMouse::Page(1));
    assert_eq!(router.self_drawn_frame().page, 0, "没在打字时滚轮不动");
    compose(&mut router, "qq", normal);
    router.handle_candidate_mouse(CandidateMouse::Page(1));
    assert_eq!(router.self_drawn_frame().page, 1);
    router.handle_candidate_mouse(CandidateMouse::Page(5));
    assert_eq!(router.self_drawn_frame().page, 2);
    router.handle_candidate_mouse(CandidateMouse::Click(qingjian_render::HitTarget::Page(-1)));
    let frame = router.self_drawn_frame();
    assert_eq!((frame.page, frame.highlight), (1, 0));
    let expected = frame.candidates.items[0].text.clone();
    assert_eq!(
        key(&mut router, b'1' as u32, Some('1'), normal).1,
        Some(expected),
        "滚过去之后数字键选的是这一页"
    );
}

#[test]
fn shift_tab_precedes_prediction_and_english_commit() {
    let mut router = router(1);
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    router.sentence = Some("可控补全".into());
    let result = key(
        &mut router,
        9,
        None,
        KeyModifiers {
            shift: true,
            ..normal
        },
    );
    assert_eq!(result.1, None);
    assert_eq!(router.sentence.as_deref(), Some("可控补全"));
    assert_eq!(
        key(&mut router, 9, None, normal).1.as_deref(),
        Some("可控补全")
    );
    let english = KeyModifiers {
        english_mode: true,
        ..normal
    };
    compose(&mut router, "hel", english);
    key(&mut router, 0x22, None, english);
    let previous = key(
        &mut router,
        9,
        None,
        KeyModifiers {
            shift: true,
            ..english
        },
    );
    assert_eq!(previous.1, None);
    assert_eq!(previous.2.page, 0);
    let expected = previous.2.candidates.items[previous.2.highlight]
        .text
        .clone();
    assert_eq!(key(&mut router, 9, None, english).1, Some(expected));
}
#[test]
fn tab_with_raw_input_and_no_candidates_is_consumed_without_commit() {
    let mut router = router(5);
    compose(&mut router, "zzzz", KeyModifiers::default());
    let result = key(&mut router, 9, None, KeyModifiers::default());
    assert_eq!(result.0, KeyOutcome::Consumed);
    assert_eq!(result.1, None);
    assert_eq!(result.2.page, 0);
}

#[test]
fn all_extra_pairs_page_chinese_candidates_without_committing() {
    let mut baseline = router(1);
    let mut router = router(1);
    router.config.extra_page_keys = vec!["[]".into(), ",.".into(), "-=".into()]
        .try_into()
        .unwrap();
    let normal = KeyModifiers::default();
    compose(&mut router, "qq", normal);
    for pair in [('[', ']'), (',', '.'), ('-', '=')] {
        let next = key(&mut router, pair.1 as u32, Some(pair.1), normal);
        assert_eq!(
            (next.0, next.1, next.2.page),
            (KeyOutcome::Consumed, None, 1)
        );
        let previous = key(&mut router, pair.0 as u32, Some(pair.0), normal);
        assert_eq!(
            (previous.0, previous.1, previous.2.page),
            (KeyOutcome::Consumed, None, 0)
        );
    }
    // 清掉额外键后，逗号恢复为原有输入行为。
    router.config.extra_page_keys = Default::default();
    compose(&mut baseline, "qq", normal);
    let expected = key(&mut baseline, 0xBC, Some(','), normal);
    let actual = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!((actual.0, actual.1), (expected.0, expected.1));
    assert_eq!(router.engine.composition(), baseline.engine.composition());
}

/// 组句中会转全角的标点：先把高亮候选上屏再补标点（`ni,` 出「你，」）；
/// 半角标点模式下候选照样上屏、标点按半角补。`,` `.` 配成翻页键时翻页优先，不上屏。
#[test]
fn punctuation_commits_highlighted_candidate() {
    let mut router = router(5);
    router.config.punct_commits = true;
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!(result.0, KeyOutcome::Consumed);
    assert_eq!(result.1.as_deref(), Some("你，"));
    router.config.full_width = false;
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!(result.1.as_deref(), Some("你,"));
    router.config.page_keys = (',', '.');
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!(result.0, KeyOutcome::Consumed);
    assert_eq!(result.1, None);
    assert_eq!(result.2.page, 0);
}
/// 不会转全角的符号（`-`）仍进英文直输段；`'` 是隔音符，进缓冲区不触发上屏，随后的标点照常上屏候选。
#[test]
fn unconvertible_symbols_do_not_commit_candidates() {
    let mut router = router(5);
    router.config.punct_commits = true;
    let normal = KeyModifiers::default();
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBD, Some('-'), normal);
    assert_eq!(result.1, None);
    let result = key(&mut router, 0x20, Some(' '), normal);
    assert_eq!(result.1.as_deref(), Some("ni- "));
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xDE, Some('\''), normal);
    assert_eq!(result.1, None);
    let result = key(&mut router, 0xBC, Some(','), normal);
    assert_eq!(result.1.as_deref(), Some("你，"));
}
/// 直通了数字再组句，`Punctuation` 的「数字后的点保持半角」状态要跟着刷新：`3` + `ni` + `.` 出「你。」不出「你.」。
#[test]
fn digit_then_composition_resets_decimal_point_state() {
    let mut router = router(5);
    router.config.punct_commits = true;
    let normal = KeyModifiers::default();
    key(&mut router, 0x33, Some('3'), normal);
    compose(&mut router, "ni", normal);
    let result = key(&mut router, 0xBE, Some('.'), normal);
    assert_eq!(result.1.as_deref(), Some("你。"));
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
/// `[general] punct_commits` 关着（缺省）：组句中的标点进英文直输段，不上屏候选；打开后上屏候选再补标点。
#[test]
fn punct_commits_off_keeps_punctuation_in_raw_segment() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    router.config.punct_commits = false;
    compose(&mut router, "ni", normal);
    assert_eq!(key(&mut router, 0xBC, Some(','), normal).1, None);
    assert_eq!(
        key(&mut router, 0x20, Some(' '), normal).1.as_deref(),
        Some("ni, ")
    );
    router.config.punct_commits = true;
    compose(&mut router, "ni", normal);
    assert_eq!(
        key(&mut router, 0xBC, Some(','), normal).1.as_deref(),
        Some("你，")
    );
}

/// 英文候选里 `-` `=` 作翻页键：`-` 翻得回上一页；第一页没得翻时 `-` 仍是单词里的连字符。
#[test]
fn english_minus_pages_back_and_stays_a_hyphen_on_the_first_page() {
    let mut router = router(1);
    router.config.page_keys = ('-', '=');
    let english = KeyModifiers {
        english_mode: true,
        ..Default::default()
    };
    compose(&mut router, "hel", english);
    assert_eq!(key(&mut router, 0xBB, Some('='), english).2.page, 1);
    let back = key(&mut router, 0xBD, Some('-'), english);
    assert_eq!(
        (back.0, back.1, back.2.page),
        (KeyOutcome::Consumed, None, 0)
    );
    assert_eq!(router.engine.composition().text(), "hel");
    key(&mut router, 0xBD, Some('-'), english);
    assert_eq!(router.engine.composition().text(), "hel-");
}

/// 中文组句里 `-` `=` 翻不动时落回原字符进直输段；`[` `]` 翻不动照旧吃键。
#[test]
fn chinese_minus_equals_fall_back_to_characters_at_page_edges() {
    let normal = KeyModifiers::default();
    let mut r = router(4);
    r.config.page_keys = ('-', '=');
    compose(&mut r, "qq", normal);
    key(&mut r, 0xBD, Some('-'), normal);
    assert_eq!(r.engine.composition().text(), "qq-");

    let mut r = router(4);
    r.config.page_keys = ('-', '=');
    compose(&mut r, "qq", normal);
    for page in 1..=2 {
        assert_eq!(key(&mut r, 0xBB, Some('='), normal).2.page, page);
    }
    assert_eq!(key(&mut r, 0xBD, Some('-'), normal).2.page, 1);
    key(&mut r, 0xBB, Some('='), normal);
    key(&mut r, 0xBB, Some('='), normal);
    assert_eq!(r.engine.composition().text(), "qq=");

    let mut r = router(4);
    compose(&mut r, "qq", normal);
    let result = key(&mut r, 0xDB, Some('['), normal);
    assert_eq!(
        (result.0, result.1, result.2.page),
        (KeyOutcome::Consumed, None, 0)
    );
    assert_eq!(r.engine.composition().text(), "qq");
}

/// 英文模式下问字、表达式的模式键是普通字母：`un` 是英文词的开头，不拆字；`?` 问字与中文模式的 `u` 不受影响（#1353）。
#[test]
fn mode_keys_are_plain_letters_in_english_mode() {
    let mut router = router(5);
    let normal = KeyModifiers::default();
    let english = KeyModifiers {
        english_mode: true,
        ..normal
    };
    for word in ["under", "version", "input"] {
        compose(&mut router, word, english);
        assert!(router.engine.english_mode(), "{word}");
        assert!(!router.engine.question_mode() && !router.engine.expression_mode());
        assert_eq!(key(&mut router, 13, None, english).1.as_deref(), Some(word));
    }

    router.engine.set_mode_keys(ModeKeys {
        question_mark: true,
        ..ModeKeys::default()
    });
    compose(&mut router, "?un", english);
    assert!(router.engine.question_mode());
    key(&mut router, 27, None, english);
    compose(&mut router, "un", normal);
    assert!(router.engine.question_mode());
}

mod grid;
mod shortcuts;
