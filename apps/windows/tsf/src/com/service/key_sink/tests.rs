//! `key_sink` 纯逻辑单测：吃键判定、宽限期、数字直通、按音节首字母预问、发音快捷键与退格删空保护。

use qingjian_platform::KeyCombo;
use qingjian_platform::protocol::{KeyEvent, KeyModifiers};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_RETURN, VK_SPACE};

use super::preflight::{is_direct_key, moves_caret, passthrough_native};
use super::{
    eats_key, eats_without_server, guard_backspace, passthrough_digit_to_app, pronounce_key,
    should_preflight_passthrough, should_preflight_syllable_jump,
};
use crate::com::key::event::to_key_event;
use crate::com::service::next::Next;

/// 中文模式（`caps` / `english_mode` 都灭）。
const CHINESE: (bool, bool) = (false, false);

fn key(vk: u32, caps: bool, english_mode: bool) -> qingjian_platform::protocol::KeyEvent {
    let mut event = to_key_event(vk, english_mode);
    event.modifiers.caps = caps;
    event.modifiers.english_mode = english_mode;
    event
}

fn with_modifiers(vk: u32, character: char, modifiers: KeyModifiers) -> KeyEvent {
    let mut event = KeyEvent::new(vk, Some(character), modifiers);
    event.modifiers = modifiers;
    event
}

#[test]
fn ordinary_panel_shortcut_after_backspace_uses_the_active_binding_only() {
    use crate::com::service::TextService;
    use qingjian_platform::protocol::{Frame, InputSettings};
    use windows::core::ComObject;

    let service: ComObject<TextService> = TextService::new().into();
    let combo = KeyCombo::SYMBOL_PANEL_DEFAULT;
    let mut event = KeyEvent::new(combo.virtual_key(), None, combo.modifiers.into());
    let bind = |symbol_panel| {
        *service.input_settings.borrow_mut() = Some(InputSettings {
            symbol_panel,
            ..InputSettings::default()
        });
    };
    assert!(!service.would_eat(&event));
    bind(Some(combo));
    for english in [false, true] {
        service.mode_state.set_english(english);
        event.modifiers.english_mode = english;
        service.shared.set_composing(true);
        assert!(!service.would_eat(&event));
        service.shared.follow_frame(&Frame::default());
        service.shared.set_emptied_backspace(true);
        assert!(service.would_eat(&event));
        service.shared.follow_frame(&Frame {
            symbol_panel: true,
            ..Frame::default()
        });
        assert!(!service.would_eat(&event));
        service.shared.follow_frame(&Frame::default());
    }
    event.modifiers.shift = false;
    assert!(!service.would_eat(&event));
    event.modifiers.shift = true;
    let custom: KeyCombo = "ctrl+alt+g".parse().unwrap();
    bind(Some(custom));
    assert!(!service.would_eat(&event));
    let remapped = KeyEvent::new(custom.virtual_key(), None, custom.modifiers.into());
    assert!(service.would_eat(&remapped));
    bind(None);
    assert!(!service.would_eat(&remapped));
}

#[test]
fn shifted_letters_without_composition_go_to_the_app() {
    // 中文模式、没在组句：Shift 敲的大写缺省**归应用**（原样打出来）
    let shifted = KeyModifiers {
        shift: true,
        ..KeyModifiers::default()
    };
    assert!(!eats_key(
        &with_modifiers(0x41, 'A', shifted),
        false,
        false,
        false,
        true
    ));
    // `[general] shift_letter = "compose"`：没在组句也吃，送去起一段组句（⇧C 接 pan 出 C盘）
    assert!(eats_key(
        &with_modifiers(0x41, 'A', shifted),
        false,
        false,
        true,
        true
    ));
    // 组句一开始，后面的 Shift 字母就被 `composing` 兜住，一律吃
    assert!(eats_key(
        &with_modifiers(0x41, 'A', shifted),
        true,
        false,
        false,
        true
    ));
    // 双拼下 Shift + V / U / I 是表达式 / 问字入口：没在组句也吃
    assert!(eats_key(
        &with_modifiers(0x56, 'V', shifted),
        false,
        false,
        false,
        true
    ));
    // 不带 Shift 的字母本来就吃
    assert!(eats_key(
        &with_modifiers(0x41, 'a', KeyModifiers::default()),
        false,
        false,
        false,
        true
    ));
    // Caps 亮着（直通大写）没在组句：归应用，组句中照吃（先把敲的拼音原样上屏）
    let caps = KeyModifiers {
        caps: true,
        ..KeyModifiers::default()
    };
    assert!(!eats_key(
        &with_modifiers(0x41, 'A', caps),
        false,
        false,
        false,
        true
    ));
    assert!(eats_key(
        &with_modifiers(0x41, 'A', caps),
        true,
        false,
        false,
        true
    ));
    // 带 Ctrl 的组合键没在组句时归应用，翻译评审中一律吃
    let ctrl_c = KeyModifiers {
        ctrl: true,
        ..KeyModifiers::default()
    };
    assert!(!eats_key(
        &with_modifiers(0x43, 'c', ctrl_c),
        false,
        false,
        false,
        true
    ));
    assert!(eats_key(
        &with_modifiers(0x43, 'c', ctrl_c),
        false,
        true,
        false,
        true
    ));
    // Ctrl + ← / → / Backspace 组句中始终吃，没在组句归应用
    for vk in [0x08u32, 0x25, 0x27] {
        let nav = KeyEvent::new(vk, None, ctrl_c);
        assert!(eats_key(&nav, true, false, false, true));
        assert!(!eats_key(&nav, false, false, false, true));
    }
    // 纯 Ctrl + 字母走 preflight_syllable_jump：开着时预问，显式快捷键不走预问，关着或带 Shift 不走
    let mut settings = qingjian_platform::protocol::InputSettings {
        syllable_jump: true,
        single_chars: Some(KeyCombo::SINGLE_CHARS_DEFAULT),
        next_word: Some(KeyCombo::NEXT_WORD_DEFAULT),
        ..Default::default()
    };
    assert!(should_preflight_syllable_jump(
        &with_modifiers(0x58, 'x', ctrl_c),
        &settings
    ));
    assert!(!should_preflight_syllable_jump(
        &with_modifiers(0x44, 'd', ctrl_c),
        &settings
    ));
    assert!(!should_preflight_syllable_jump(
        &with_modifiers(0x56, 'v', ctrl_c),
        &settings
    ));
    let ctrl_shift = KeyModifiers {
        ctrl: true,
        shift: true,
        ..KeyModifiers::default()
    };
    assert!(!should_preflight_syllable_jump(
        &with_modifiers(0x58, 'X', ctrl_shift),
        &settings
    ));
    settings.syllable_jump = false;
    assert!(!should_preflight_syllable_jump(
        &with_modifiers(0x58, 'x', ctrl_c),
        &settings
    ));
}

#[test]
fn english_letters_go_to_the_app_without_english_candidates() {
    let english = KeyModifiers {
        english_mode: true,
        ..KeyModifiers::default()
    };
    let h = with_modifiers(0x48, 'h', english);
    // 不给英文候选（Photoshop 画布上的 H 是抓手工具）：没在组句归应用
    assert!(!eats_key(&h, false, false, false, false));
    // 给英文候选：送去组英文词
    assert!(eats_key(&h, false, false, false, true));
    // 组句中照吃
    assert!(eats_key(&h, true, false, false, false));
}

#[test]
fn letters_are_eaten_only_in_chinese_mode_within_grace() {
    let (caps, english) = CHINESE;
    assert!(eats_without_server(&key(0x41, caps, english), true)); // A
    assert!(!eats_without_server(&key(0x41, true, english), true)); // Caps 亮着是直通英文
    assert!(!eats_without_server(&key(0x41, caps, true), true)); // 英文模式
}

/// 宽限一过（或起不出 Server），连拼音字母也放行：死键盘比漏字母难看。
#[test]
fn nothing_is_eaten_once_the_launch_grace_expires() {
    let (caps, english) = CHINESE;
    assert!(!eats_without_server(&key(0x41, caps, english), false));
    assert!(!eats_without_server(&key(0x41, false, true), false));
    assert!(!eats_without_server(&key(0xBD, caps, english), false));
}

#[test]
fn punctuation_digits_and_command_keys_go_to_the_app() {
    let (caps, english) = CHINESE;
    // `-`（0xBD）、数字 2、`@`：中文模式会话外都是原样交给应用的键
    assert!(!eats_without_server(&key(0xBD, caps, english), true));
    assert!(!eats_without_server(&key(0x32, caps, english), true));
    assert!(!eats_without_server(&key(0x32, true, english), true));
    // Ctrl+C 这类组合键一律归应用
    let mut combo = key(0x43, caps, english);
    combo.modifiers = KeyModifiers {
        ctrl: true,
        ..combo.modifiers
    };
    assert!(!eats_without_server(&combo, true));
}

/// 数字与半角标点都在 Test 里先问 Server；字母、空格与快捷键不走这条。
#[test]
fn digits_and_punctuation_are_asked_in_test() {
    let none = KeyModifiers::default();
    for (vk, c) in [(0x32, '2'), (0xBE, '.'), (0xBD, '-'), (0xDE, '\'')] {
        assert!(is_direct_key(&with_modifiers(vk, c, none)), "{c}");
    }
    for (vk, c) in [(0x41, 'a'), (0x20, ' ')] {
        assert!(!is_direct_key(&with_modifiers(vk, c, none)), "{c}");
    }
    let ctrl = KeyModifiers { ctrl: true, ..none };
    assert!(!is_direct_key(&with_modifiers(0xBE, '.', ctrl)));
}

#[test]
fn passthrough_digits_go_to_the_app_not_ime_insert() {
    // 无待上屏前缀的数字：真正放行（绿联 IS_NUMERIC_PASSWORD 等光标不跟 InsertText 的场景）
    assert!(passthrough_digit_to_app('3', None));
    assert!(passthrough_digit_to_app('0', Some("")));
    assert!(passthrough_native(&Next::Document {
        consumed: false,
        commit: None,
        preedit: String::new(),
        caret: None,
    }));
    assert!(passthrough_native(&Next::Abort));
    // 只收到 `OnKeyDown` 的非数字仍由壳插入；有前缀 / 已 Consumed 时不能 Test 放行
    assert!(!passthrough_digit_to_app('-', None));
    assert!(!passthrough_digit_to_app('3', Some("hello")));
    assert!(!passthrough_native(&Next::Document {
        consumed: true,
        commit: None,
        preedit: String::new(),
        caret: None,
    }));
    assert!(!passthrough_native(&Next::Document {
        consumed: false,
        commit: Some("hi".into()),
        preedit: String::new(),
        caret: None,
    }));
}

#[test]
fn pronounce_shortcut_is_forwarded_only_while_composing() {
    let ctrl_alt = KeyModifiers {
        ctrl: true,
        alt: true,
        ..KeyModifiers::default()
    };
    let combo: KeyCombo = "control+option+p".parse().unwrap();
    let press = with_modifiers(0x50, 'p', ctrl_alt);
    assert!(pronounce_key(&press, true, Some(combo)));
    // 没在组句：不接管，应用照常收到这个键
    assert!(!pronounce_key(&press, false, Some(combo)));
    // 缺省不绑定
    assert!(!pronounce_key(&press, true, None));
    // 单按 `p`、Ctrl+P、Ctrl+Alt+Win+P 都不算
    for extra in [
        KeyModifiers::default(),
        KeyModifiers {
            ctrl: true,
            ..KeyModifiers::default()
        },
        KeyModifiers {
            ctrl: true,
            alt: true,
            win: true,
            ..KeyModifiers::default()
        },
    ] {
        assert!(!pronounce_key(
            &with_modifiers(0x50, 'p', extra),
            true,
            Some(combo)
        ));
    }
    // 设置里换成字母组合后按新组合匹配
    let combo: KeyCombo = "ctrl+j".parse().unwrap();
    assert!(pronounce_key(
        &with_modifiers(
            0x4A,
            'j',
            KeyModifiers {
                ctrl: true,
                ..KeyModifiers::default()
            }
        ),
        true,
        Some(combo)
    ));
    assert!(!pronounce_key(&press, true, Some(combo)));
}

/// 退格的「删空保护」：只有刚删空之后的自动重复才吃。
///
/// 没在组句时长按退格（打一串数字那种）不能被吃 —— 吃了就打断系统的自动重复，
/// 只删得掉一个字。
#[test]
fn repeat_backspace_is_guarded_only_right_after_emptying() {
    let repeat = key(VK_BACK.0 as u32, CHINESE.0, CHINESE.1).with_repeat(true);
    let manual = key(VK_BACK.0 as u32, CHINESE.0, CHINESE.1);

    // 刚把组句删空：自动重复要拦下来
    assert!(guard_backspace(&repeat, true));
    // 没删空过：自动重复放行，让系统自己重复
    assert!(!guard_backspace(&repeat, false));
    // 手动按的一记永远不管是哪一档
    assert!(!guard_backspace(&manual, true));
    assert!(!guard_backspace(&manual, false));
    // 别的键与退格无关
    let other = key(0x41, CHINESE.0, CHINESE.1).with_repeat(true);
    assert!(!guard_backspace(&other, true));
}

#[test]
fn passthrough_context_keys_preflight_outside_composition() {
    let space = KeyEvent::new(VK_SPACE.0 as u32, Some(' '), KeyModifiers::default());
    let enter = KeyEvent::new(VK_RETURN.0 as u32, Some('\r'), KeyModifiers::default());
    let back = KeyEvent::new(VK_BACK.0 as u32, None, KeyModifiers::default());
    let upper_c = KeyEvent::new(
        0x43,
        Some('C'),
        KeyModifiers {
            shift: true,
            ..KeyModifiers::default()
        },
    );
    let english_upper = KeyEvent::new(
        0x43,
        Some('C'),
        KeyModifiers {
            shift: true,
            english_mode: true,
            ..KeyModifiers::default()
        },
    );
    let ctrl_space = KeyEvent::new(
        VK_SPACE.0 as u32,
        Some(' '),
        KeyModifiers {
            ctrl: true,
            ..KeyModifiers::default()
        },
    );
    let left = KeyEvent::new(0x25, None, KeyModifiers::default());

    assert!(should_preflight_passthrough(&space));
    assert!(should_preflight_passthrough(&enter));
    assert!(should_preflight_passthrough(&back));
    assert!(should_preflight_passthrough(&upper_c));
    assert!(!should_preflight_passthrough(&english_upper));
    assert!(!should_preflight_passthrough(&ctrl_space));
    assert!(!should_preflight_passthrough(&left));
    // 方向键只在刚打完数字时另外报
    assert!(moves_caret(&left));
    assert!(!moves_caret(&space));
}
