//! 同音字比候选条数上限还多的音节：每个字都翻得到，不正好读这个音的词照常截断。

use std::collections::HashSet;

use qingjian_dictionary::Dictionary;

use super::*;
use crate::nine_key::Keypad;

const CHARS: u32 = 900;

/// `yi` 有 [`CHARS`] 个字，外加一批读 `yi …` 的两字词。
fn dictionary() -> Dictionary {
    let mut lines = String::new();
    for i in 0..CHARS {
        let ch = char::from_u32(0x4E00 + i).unwrap();
        lines.push_str(&format!("{ch}\tyi\t{}\n", CHARS - i));
        let tail = char::from_u32(0x6E00 + i).unwrap();
        lines.push_str(&format!("{ch}{tail}\tyi ge\t{}\n", 90_000 - i));
    }
    Dictionary::parse(&lines).unwrap()
}

/// 候选里有几个不重复的单字；顺便确认没有重复。
fn chars_in(engine: &Engine) -> usize {
    let items = engine.query().unwrap().candidates.items;
    let chars: Vec<&str> = items
        .iter()
        .map(|c| c.text.as_str())
        .filter(|text| text.chars().count() == 1)
        .collect();
    let unique: HashSet<&str> = chars.iter().copied().collect();
    assert_eq!(unique.len(), chars.len());
    unique.len()
}

#[test]
fn every_homophone_is_listed_in_each_scheme() {
    let mut full = Engine::new(dictionary());
    full.set_input("yi");
    assert_eq!(chars_in(&full), CHARS as usize);

    let mut shuangpin = Engine::new(dictionary());
    shuangpin.set_shuangpin(Some(Scheme::Xiaohe));
    shuangpin.set_input("yi");
    assert_eq!(chars_in(&shuangpin), CHARS as usize);

    let mut nine_key = Engine::new(dictionary());
    nine_key.set_nine_key(true);
    nine_key.set_keypad(Keypad::Nine);
    nine_key.set_input("94");
    assert!(nine_key.pin_nine_key("yi"));
    assert_eq!(chars_in(&nine_key), CHARS as usize);
}

#[test]
fn single_char_mode_lists_every_homophone() {
    let mut engine = Engine::new(dictionary());
    engine.set_input("yi");
    assert!(engine.toggle_single_chars());
    assert_eq!(chars_in(&engine), CHARS as usize);
}

#[test]
fn an_unfinished_syllable_still_stops_at_the_limit() {
    let mut engine = Engine::new(dictionary());
    engine.set_input("y");
    assert!(engine.query().unwrap().candidates.items.len() <= MAX_CANDIDATES);
}
