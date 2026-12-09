//! 成对符号（#928）：中文括号补右半边、光标退回；紧接着的右半边让 DLL 核对后跳过；
//! 英文模式缺省不成对，开了才补半角括号。
use crate::dispatch::{Router, RouterConfig};
use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;
use qingjian_platform::Config;
use qingjian_platform::protocol::{
    CaretEdit, ClientMessage, KeyEvent, KeyModifiers, KeyOutcome, PROTOCOL_VERSION, ServerMessage,
    SessionId,
};

/// 回 (吃不吃, 上屏文本, 光标编辑)。
fn press(router: &mut Router, event: KeyEvent) -> (KeyOutcome, Option<String>, Option<CaretEdit>) {
    match router.handle(ClientMessage::Key {
        session: SessionId(1),
        event,
    }) {
        Some(ServerMessage::KeyResult {
            outcome,
            commit,
            caret,
            ..
        }) => (outcome, commit, caret),
        other => panic!("expected key result, got {other:?}"),
    }
}

fn typed(c: char, modifiers: KeyModifiers) -> KeyEvent {
    // 虚拟键码对标点无所谓，按字符走；避开小键盘段
    KeyEvent::new(0xBA, Some(c), modifiers)
}

fn router() -> Router {
    let mut router = Router::new(
        Engine::new(Dictionary::parse("你\tni\t9000\n").unwrap()),
        RouterConfig::default(),
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    // 按 Windows 的缺省（中文开、英文关）显式设：配置缺省随平台不同，这些测试在 macOS 上也跑
    router.engine.set_pair_punctuation(true, false);
    router
}

#[test]
fn chinese_brackets_pair_and_the_closer_skips() {
    let mut router = router();
    let chinese = KeyModifiers::default();
    assert_eq!(
        press(&mut router, typed('(', chinese)),
        (
            KeyOutcome::Consumed,
            Some("（）".to_owned()),
            Some(CaretEdit::Back(1))
        )
    );
    // 中间打了字之后敲右括号：交给 DLL 核对后跳过
    press(&mut router, typed('1', chinese));
    assert_eq!(
        press(&mut router, typed(')', chinese)),
        (
            KeyOutcome::Consumed,
            Some("）".to_owned()),
            Some(CaretEdit::Skip('）'))
        )
    );
}

#[test]
fn english_mode_pairs_half_width_only_when_switched_on() {
    let mut router = router();
    let english = KeyModifiers {
        english_mode: true,
        ..KeyModifiers::default()
    };
    assert_eq!(
        press(&mut router, typed('(', english)),
        (KeyOutcome::Passthrough, None, None)
    );
    router.engine.set_pair_punctuation(true, true);
    assert_eq!(
        press(&mut router, typed('(', english)),
        (
            KeyOutcome::Consumed,
            Some("()".to_owned()),
            Some(CaretEdit::Back(1))
        )
    );
}

#[test]
fn startup_config_applies_both_pair_switches() {
    let mut config = Config::default();
    config.general.pair_punctuation = false;
    config.general.english_pair_punctuation = true;
    let mut router = Router::new(
        Engine::new(Dictionary::parse("你\tni\t9000\n").unwrap()),
        RouterConfig::from(&config),
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });

    assert_eq!(
        press(&mut router, typed('(', KeyModifiers::default())),
        (KeyOutcome::Consumed, Some("（".to_owned()), None)
    );
    let english = KeyModifiers {
        english_mode: true,
        ..KeyModifiers::default()
    };
    // 总开关关着时，英文子开关也不生效
    assert_eq!(
        press(&mut router, typed('(', english)),
        (KeyOutcome::Passthrough, None, None)
    );

    config.general.pair_punctuation = true;
    let mut router = Router::new(
        Engine::new(Dictionary::parse("你\tni\t9000\n").unwrap()),
        RouterConfig::from(&config),
    );
    router.handle(ClientMessage::OpenSession {
        session: SessionId(1),
        app: None,
        protocol: PROTOCOL_VERSION,
    });
    assert_eq!(
        press(&mut router, typed('(', english)),
        (
            KeyOutcome::Consumed,
            Some("()".to_owned()),
            Some(CaretEdit::Back(1))
        )
    );
}

#[test]
fn single_backspace_right_after_pair_requests_delete_pair_once() {
    let mut router = router();
    let chinese = KeyModifiers::default();
    assert_eq!(
        press(&mut router, typed('(', chinese)),
        (
            KeyOutcome::Consumed,
            Some("（）".to_owned()),
            Some(CaretEdit::Back(1))
        )
    );
    // 自动重复退格不触发双删
    let repeat_back = KeyEvent::new(0x08, None, chinese).with_repeat(true);
    assert_eq!(
        press(&mut router, repeat_back),
        (KeyOutcome::Passthrough, None, None)
    );
    // 单次退格：放行退格本身，同时让 DLL 核对/短窗口删掉补上的右半边
    let back = KeyEvent::new(0x08, None, chinese);
    assert_eq!(
        press(&mut router, back),
        (
            KeyOutcome::Passthrough,
            None,
            Some(CaretEdit::DeletePair {
                opener: '（',
                closer: '）',
            })
        )
    );
    // 再按一次退格不再双删
    assert_eq!(
        press(&mut router, back),
        (KeyOutcome::Passthrough, None, None)
    );
    // 中间打过字后退格不再双删
    press(&mut router, typed('(', chinese));
    press(&mut router, typed('1', chinese));
    assert_eq!(
        press(&mut router, back),
        (KeyOutcome::Passthrough, None, None)
    );
}
