//! 空闲时打开符号面板，组句中「修饰键 + 数字」上屏译词。

use crate::support::{
    KeyEvent, KeyModifiers, KeyOutcome, RouterConfig, SHIFT, TRANSLATE, TRANSLATE_SECOND, WIN,
    digit_with, function_key, preedit, press, router, router_with, slot_of, type_letters,
};
use qingjian_core::PanelGroup;
use qingjian_platform::KeyCombo;

fn panel_key(combo: KeyCombo, english_mode: bool) -> KeyEvent {
    let mut modifiers = KeyModifiers::from(combo.modifiers);
    modifiers.english_mode = english_mode;
    KeyEvent::new(combo.virtual_key(), Some(combo.key), modifiers)
}

#[test]
fn symbol_panel_shortcut_opens_offline_and_commits_to_the_current_session() {
    let combo = KeyCombo::SYMBOL_PANEL_DEFAULT;
    for english in [false, true] {
        let mut router = router_with(RouterConfig {
            cloud_enabled: false,
            symbol_panel: Some(combo),
            ..RouterConfig::default()
        });
        let key = panel_key(combo, english);
        let (outcome, commit, frame) = press(&mut router, key);
        assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
        assert!(frame.symbol_panel && !frame.panel_text_box);
        let panel = router.engine_mut().symbol_panel().unwrap();
        assert_eq!(panel.group(), PanelGroup::Symbols);
        let first = panel.section().items[0].text.clone();
        assert!(!first.is_empty());
        let (outcome, _, frame) = press(&mut router, key);
        assert_eq!(outcome, KeyOutcome::Passthrough);
        assert!(frame.symbol_panel);
        let (outcome, commit, frame) = press(&mut router, function_key(0x0D));
        assert_eq!((outcome, commit), (KeyOutcome::Consumed, Some(first)));
        assert!(frame.is_empty());
    }
}

#[test]
fn symbol_panel_shortcut_works_after_backspacing_the_entire_composition() {
    let combo = KeyCombo::SYMBOL_PANEL_DEFAULT;
    let mut router = router_with(RouterConfig {
        symbol_panel: Some(combo),
        ..RouterConfig::default()
    });
    type_letters(&mut router, "ni");
    assert!(!press(&mut router, function_key(0x08)).2.is_empty());
    assert!(press(&mut router, function_key(0x08)).2.is_empty());
    let event = KeyEvent::new(combo.virtual_key(), None, combo.modifiers.into());
    let (outcome, commit, frame) = press(&mut router, event);
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert!(frame.symbol_panel && !frame.panel_text_box);
}

#[test]
fn symbol_panel_shortcut_yields_to_composition_and_respects_remapping() {
    let old = panel_key(KeyCombo::SYMBOL_PANEL_DEFAULT, false);
    let combo = "ctrl+alt+g".parse().unwrap();
    let new = panel_key(combo, false);
    let mut router = router_with(RouterConfig {
        symbol_panel: Some(combo),
        ..RouterConfig::default()
    });
    assert_eq!(press(&mut router, old).0, KeyOutcome::Passthrough);
    assert!(press(&mut router, new).2.symbol_panel);
    assert!(press(&mut router, function_key(0x1B)).2.is_empty());
    let before = type_letters(&mut router, "nihao").2;
    let (outcome, commit, frame) = press(&mut router, new);
    assert_eq!((outcome, commit), (KeyOutcome::Passthrough, None));
    assert!(!frame.symbol_panel);
    assert_eq!(preedit(&frame), preedit(&before));
    assert!(press(&mut router, function_key(0x26)).2.symbol_panel);

    let mut disabled = router_with(RouterConfig {
        symbol_panel: None,
        ..RouterConfig::default()
    });
    for key in [old, new] {
        let (outcome, _, frame) = press(&mut disabled, key);
        assert_eq!(outcome, KeyOutcome::Passthrough);
        assert!(frame.is_empty());
    }
}

#[test]
fn alt_digit_commits_first_translation() {
    let mut router = router();
    let (_, _, frame) = type_letters(&mut router, "nihao");
    let slot = slot_of(&frame, "你好");
    // 缺省译词键（mac ⌥ / Windows Ctrl）+ 数字：上屏那个候选的第一个译词，组句结束。
    let (outcome, commit, after) = press(&mut router, digit_with(slot, TRANSLATE));
    assert_eq!(
        (outcome, commit.as_deref()),
        (KeyOutcome::Consumed, Some("hello"))
    );
    assert!(after.is_empty());
}

#[test]
fn second_translation_key_without_second_sense_is_swallowed() {
    let mut router = router();
    let (_, _, frame) = type_letters(&mut router, "nihao");
    let slot = slot_of(&frame, "你好");
    // 样例释义表里「你好」只有一条译文：第二个译词键（Shift+译词键）+ 数字吞掉不动，组句还在。
    let (outcome, commit, after) = press(&mut router, digit_with(slot, TRANSLATE_SECOND));
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert_eq!(preedit(&after), "ni'hao");
}

#[test]
fn unconfigured_modifier_digit_is_not_a_selection() {
    // Shift+4 就是普通的 `$`；Win+1 没配到快捷键，归应用。
    let mut router = router_with(RouterConfig {
        // 组句中标点进直输段的老行为（`punct_commits` 关），`$` 才会留在拼音行里
        punct_commits: false,
        ..RouterConfig::default()
    });
    type_letters(&mut router, "nihao");
    let (outcome, commit, frame) = press(&mut router, digit_with(4, SHIFT));
    assert_eq!((outcome, commit), (KeyOutcome::Consumed, None));
    assert!(preedit(&frame).contains('$'), "{}", preedit(&frame));
    let (outcome, commit, _) = press(&mut router, digit_with(1, WIN));
    assert_eq!((outcome, commit), (KeyOutcome::Passthrough, None));
}
