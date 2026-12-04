//! 混输满码后的形码标点规则，短码、空码与默认拼音行为保持不变。

use super::{mixed, wubi};
use crate::{CodeScheme, CustomPhrase};
use qingjian_dictionary::CodeTable;

#[test]
fn mixed_code_punctuation_requires_an_enabled_rule_and_a_full_code_match() {
    for (auto_commit, top) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut engine = mixed();
        engine.set_mixed_code_rules(auto_commit, top);
        for input in ["g", "ga", "gan", "ggll", "zzzz", "ggllg"] {
            engine.set_input(input);
            assert_eq!(
                engine.composing_code(),
                input == "ggll" && (auto_commit || top),
                "{auto_commit}/{top}/{input}"
            );
        }
    }
}

#[test]
fn pure_code_punctuation_preserves_short_and_empty_code_rules() {
    let mut engine = wubi();
    for input in ["g", "ga", "ggll", "zzzz"] {
        engine.set_input(input);
        assert!(engine.composing_code(), "{input}");
    }
}

#[test]
fn mixed_ambiguous_full_code_keeps_highlight_selection_available() {
    for (auto_commit, top) in [(true, false), (false, true), (true, true)] {
        let mut engine = mixed();
        engine.set_code_scheme(Some(CodeScheme::new(
            "wubi",
            CodeTable::parse("甲\taaaa\t10\n乙\taaaa\t5\n").unwrap(),
        )));
        engine.set_mixed_code_rules(auto_commit, top);
        engine.set_input("aaaa");
        assert!(engine.commit_unique_code().is_none());
        assert!(engine.composing_code());
        let candidates = engine.query().unwrap().candidates.items;
        assert_eq!(candidates.len(), 2);
        assert_eq!(engine.commit(&candidates[1]), "乙");
        assert!(engine.composition().is_empty());
    }
}

#[test]
fn code_punctuation_does_not_override_non_code_states() {
    let mut engine = mixed();
    engine.set_mixed_code_rules(true, true);
    for input in ["", "ggLL", "gg-ll", "ggll?"] {
        engine.set_input(input);
        assert!(!engine.composing_code(), "{input}");
    }
    engine.set_input("ggll");
    engine.move_cursor_left();
    assert!(!engine.composing_code());
    engine.move_cursor_end();
    assert!(engine.composing_code());
    engine.set_english_mode(true);
    assert!(!engine.composing_code());
    engine.set_english_mode(false);
    engine.enter_aux();
    assert!(!engine.composing_code());
}

#[test]
fn blocked_full_code_is_not_treated_as_selectable_code() {
    let mut engine = mixed();
    engine.set_mixed_code_rules(true, true);
    engine.set_blocked_words(vec!["一".to_owned()]);
    engine.set_input("ggll");
    assert!(engine.query().unwrap().candidates.items.is_empty());
    assert!(!engine.composing_code());
    assert_eq!(engine.composition().text(), "ggll");
}

#[test]
fn single_character_filter_keeps_phrase_only_code_selectable() {
    let mut engine = mixed();
    engine.set_mixed_code_rules(true, true);
    engine.set_input("gant");
    engine.toggle_single_chars();
    assert!(!engine.query().unwrap().candidates.items.is_empty());
    assert!(engine.composing_code());
    assert_eq!(engine.composition().text(), "gant");
}

#[test]
fn custom_phrase_remains_selectable_when_the_code_word_is_blocked() {
    let mut engine = mixed();
    engine.set_mixed_code_rules(true, true);
    engine.set_blocked_words(vec!["一".to_owned()]);
    engine
        .set_custom_phrases(vec![CustomPhrase::new("ggll", "自定义")])
        .unwrap();
    engine.set_input("ggll");
    assert!(!engine.query().unwrap().candidates.items.is_empty());
    assert!(engine.composing_code());
}
