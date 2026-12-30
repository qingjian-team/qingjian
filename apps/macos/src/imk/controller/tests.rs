//! 中文模式下的大写字母分流。

use objc2_app_kit::NSEventModifierFlags as Flags;
use qingjian_core::{Engine, ShuangpinScheme};
use qingjian_dictionary::Dictionary;

use super::text::push_uppercase;

#[test]
fn caps_lock_bypasses_shift_letter_composition() {
    let mut engine = Engine::new(Dictionary::parse("").unwrap());
    assert!(!push_uppercase(&mut engine, 'C', Flags::Shift));
    engine.set_shift_letter_compose(true);

    for c in ['A', 'B', 'C'] {
        assert!(!push_uppercase(&mut engine, c, Flags::CapsLock));
    }
    assert!(engine.composition().is_empty());

    assert!(push_uppercase(&mut engine, 'C', Flags::Shift));
    for c in "pan".chars() {
        engine.push(c);
    }
    assert_eq!(engine.composition().text(), "cpan");
    assert_eq!(engine.take_raw(), "Cpan");
}

#[test]
fn caps_lock_does_not_trigger_shuangpin_mode_keys() {
    let mut engine = Engine::new(Dictionary::parse("").unwrap());
    engine.set_shuangpin(Some(ShuangpinScheme::Xiaohe));

    for c in ['U', 'V'] {
        assert!(!push_uppercase(&mut engine, c, Flags::CapsLock));
        assert!(engine.composition().is_empty());
        assert!(push_uppercase(&mut engine, c, Flags::Shift));
        assert_eq!(engine.take_raw(), c.to_string());
    }
}
