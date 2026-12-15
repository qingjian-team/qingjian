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

#[test]
fn fourteen_key_fuzzy_pinyin_finds_variant_and_consumes_exact_keys() {
    let dict = Dictionary::parse("知道\tzhi dao\t9000\n知\tzhi\t8000\n道\tdao\t8000\n").unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    engine.set_keypad(Keypad::Fourteen);
    engine.set_fuzzy(FuzzyRules {
        z_zh: true,
        ..FuzzyRules::default()
    });

    // ZUDAO = zi(ZU) + dao(DAO) → 知道
    engine.set_input("ZUDAO");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "知道");
    assert_eq!(query.marked_text(), "zi'dao");

    // 选单字「知」(zhi，3 字母) 只消耗 ZU（2 键），剩余 DAO
    let zhi = query
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "知")
        .unwrap();
    assert_eq!(engine.commit(&zhi), "");
    assert_eq!(engine.held_text(), "知");
    assert_eq!(engine.composition().text(), "DAO");
}

#[test]
fn fourteen_key_english_mixed_input_finds_words() {
    let dict = Dictionary::parse("你好\tni hao\t9000\n").unwrap();
    let english = WordList::parse("app\tapp\t4860\nWiFi\twifi\t3940\n").unwrap();
    let mut engine = Engine::new(dict).with_english(english);
    engine.set_nine_key(true);
    engine.set_keypad(Keypad::Fourteen);

    // app -> AOO, WiFi -> QUDU
    engine.set_input("AOO");
    let app = engine.query().unwrap();
    assert_eq!(app.candidates.items[0].text, "app");
    assert_eq!(app.candidates.items[0].kind, CandidateKind::English);

    engine.set_input("QUDU");
    let wifi = engine.query().unwrap();
    assert_eq!(wifi.candidates.items[0].text, "WiFi");
}
