//! 十四键：全键盘两两并键的码与九宫格走同一条管线，只换码表。

use super::*;
use crate::nine_key::Keypad;

fn fourteen_key() -> Engine {
    let dict =
        Dictionary::parse("你好\tni hao\t9000\n比较\tbi jiao\t5000\n不\tbu\t8000\n").unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    engine.set_keypad(Keypad::Fourteen);
    engine
}

#[test]
fn codes_find_words_across_paired_letters() {
    // BUGAO：bi / ni / bu / nu… 加 gao / hao，读得通的首选是 你好
    let mut engine = fourteen_key();
    engine.set_input("BUGAO");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "你好");
    assert_eq!(query.marked_text(), "ni'hao");
    assert!(query.pinyin_choices.iter().any(|choice| choice == "bi"));
}

#[test]
fn shift_letter_compose_keeps_codes_uppercase() {
    let mut engine = fourteen_key();
    engine.set_shift_letter_compose(true);
    engine.push('B');
    engine.push('U');
    assert_eq!(engine.composition().text(), "BU");
}

#[test]
fn backspace_unpins_back_to_fourteen_key_codes() {
    let mut engine = fourteen_key();
    engine.set_input("BUGAO");
    assert!(engine.pin_nine_key("ni"));
    assert_eq!(engine.composition().text(), "ni'GAO");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "你好");
    // 退格把末尾选定的 ni 整个退回十四键的码，不是九宫格的数字
    engine.set_input("BU");
    assert!(engine.pin_nine_key("ni"));
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "BU");
}

#[test]
fn enter_commits_the_spelled_pinyin_not_the_codes() {
    let mut engine = fourteen_key();
    engine.set_input("BUGAO");
    assert_eq!(engine.take_raw(), "nihao");
    // 定下了一部分时上屏的仍是拼音行上的写法
    engine.set_input("BUGAO");
    assert!(engine.pin_nine_key("bi"));
    let shown = engine.query().unwrap().marked_text().replace('\'', "");
    assert!(shown.starts_with("bi"));
    assert_eq!(engine.take_raw(), shown);
}
