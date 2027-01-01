//! 全拼相邻换位提示：常规结果、扩展词库、唯一性与隐私门禁。

use super::{CountingLearner, HashMap};
use crate::{BlockedWord, Engine};
use qingjian_dictionary::Dictionary;

const BASE: &str = "无\twu\t10\n关\tguan\t10\n";
const TARGET: &str = "雅思口语\tya si kou yu\t100\n";

fn engine_with(extras: &[&str]) -> Engine {
    let extra = extras
        .iter()
        .map(|source| Dictionary::parse(source).unwrap())
        .collect();
    let mut engine = Engine::new(Dictionary::parse(BASE).unwrap())
        .with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_extra_dictionaries(extra);
    engine
}

fn commit_hint(engine: &mut Engine, input: &str) -> String {
    engine.set_input(input);
    let query = engine.query().unwrap();
    let hint = engine.transpose_hint(&query).expect("应有唯一换位提示");
    let text = hint.text.clone();
    let committed = engine.commit_transpose_hint(&hint);
    assert_eq!(committed, text);
    assert!(engine.composition().is_empty());
    committed
}

#[test]
fn unique_transposition_in_extension_dictionary_can_be_committed() {
    let mut engine = engine_with(&[TARGET]);
    engine.set_input("yasiokuyu");
    let query = engine.query().unwrap();
    assert!(
        query.candidates.items.is_empty(),
        "{:?}",
        query.candidates.items
    );
    assert!(query.correction.is_none());
    let hint = engine.transpose_hint(&query).expect("唯一扩展词应提示");
    assert_eq!(hint.text, "雅思口语");
    assert_eq!(hint.syllables, ["ya", "si", "kou", "yu"]);
    assert_eq!(commit_hint(&mut engine, "yasiokuyu"), "雅思口语");
    assert_eq!(
        engine.learner().choice_weight("yasiokuyu", "雅思口语"),
        1,
        "上屏走正常中文候选的学习路径"
    );
    engine.set_input("yasiokuyu");
    assert!(engine.transpose_hint(&engine.query().unwrap()).is_some());
}

#[test]
fn only_one_distinct_word_may_match_and_duplicate_entries_are_deduplicated() {
    let mut engine = engine_with(&[TARGET, "雅思抠语\tya si kou yu\t50\n"]);
    engine.set_input("yasiokuyu");
    assert!(engine.transpose_hint(&engine.query().unwrap()).is_none());
    // 同一个词在两本扩展词典里都有不是歧义。
    let mut engine = engine_with(&[TARGET, TARGET]);
    assert_eq!(commit_hint(&mut engine, "yasiokuyu"), "雅思口语");
}

#[test]
fn only_exact_extension_words_of_the_whole_reading_are_hints() {
    for extra in [
        // 读音多一个音节、少一个音节或换了一个韵母，都不是同一个词。
        "雅思口语班\tya si kou yu ban\t100\n",
        "雅思口\tya si kou\t100\n",
        "雅思口艺\tya si kou yi\t100\n",
    ] {
        let mut engine = engine_with(&[extra]);
        engine.set_input("yasiokuyu");
        assert!(engine.transpose_hint(&engine.query().unwrap()).is_none());
    }
    // 主词典不参与这一路；没有扩展词库就没有提示。
    let mut engine = Engine::new(Dictionary::parse(TARGET).unwrap());
    engine.set_input("yasiokuyu");
    assert!(engine.transpose_hint(&engine.query().unwrap()).is_none());
}

#[test]
fn only_the_target_among_candidates_suppresses_the_hint() {
    let mut engine = engine_with(&[TARGET, "雅思哦苦于\tya si o ku yu\t100\n"]);
    engine.set_input("yasiokuyu");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "雅思哦苦于");
    assert_eq!(engine.transpose_hint(&query).unwrap().text, "雅思口语");

    // 目标词已经能直接选到，不再给出第二个入口。
    engine
        .set_custom_phrases(vec![crate::CustomPhrase::new("yasiokuyu", "雅思口语")])
        .unwrap();
    let query = engine.query().unwrap();
    assert!(query.candidates.items.iter().any(|c| c.text == "雅思口语"));
    assert!(engine.transpose_hint(&query).is_none());
}

#[test]
fn traditional_hints_use_the_same_text_as_displayed_candidates() {
    let mut engine = engine_with(&[TARGET]);
    engine.set_traditional(crate::TraditionalVariant::Standard);
    assert_eq!(commit_hint(&mut engine, "yasiokuyu"), "雅思口語");
    assert_eq!(engine.learner().choice_weight("yasiokuyu", "雅思口语"), 1);
    engine
        .set_custom_phrases(vec![crate::CustomPhrase::new("yasiokuyu", "雅思口語")])
        .unwrap();
    engine.set_input("yasiokuyu");
    assert!(engine.transpose_hint(&engine.query().unwrap()).is_none());
}

#[test]
fn existing_correction_and_spelling_switch_suppress_hints() {
    // 常规拼写纠错已经给出结果时同样让位。
    let mut engine = engine_with(&[TARGET, "剑桥\tjian qiao\t100\n"]);
    engine.set_input("jainqiao");
    let query = engine.query().unwrap();
    assert!(
        query.correction.is_some() || !query.candidates.items.is_empty(),
        "常规纠错已有结果"
    );
    assert!(engine.transpose_hint(&query).is_none());
    engine.set_spelling_correction(false);
    engine.set_input("yasiokuyu");
    let query = engine.query().unwrap();
    assert!(query.correction.is_none() && query.candidates.items.is_empty());
    assert!(engine.transpose_hint(&query).is_none());
}

#[test]
fn blocked_private_and_non_full_pinyin_inputs_never_hint() {
    let mut engine = engine_with(&[TARGET]);
    engine.set_input("yasiokuyu");
    let query = engine.query().unwrap();
    assert!(engine.transpose_hint(&query).is_some());
    engine.set_blocked_words(vec![BlockedWord::exact("雅思口语").unwrap()]);
    assert!(engine.transpose_hint(&query).is_none());
    engine.set_blocked_words(Vec::new());
    assert!(engine.transpose_hint(&query).is_some());
    // 屏蔽词与另一个词都吻合时，不把剩下那个当成唯一答案。
    let mut ambiguous = engine_with(&[TARGET, "雅思抠语\tya si kou yu\t50\n"]);
    ambiguous.set_blocked_words(vec![BlockedWord::exact("雅思抠语").unwrap()]);
    ambiguous.set_input("yasiokuyu");
    assert!(
        ambiguous
            .transpose_hint(&ambiguous.query().unwrap())
            .is_none()
    );
    engine.set_private(true);
    assert!(engine.transpose_hint(&query).is_none());
    engine.set_private(false);
    assert!(engine.transpose_hint(&query).is_some());
    engine.set_shuangpin(Some(crate::ShuangpinScheme::Xiaohe));
    assert!(engine.transpose_hint(&query).is_none());
    engine.set_shuangpin(None);
    engine.set_zhuyin_mode(true);
    assert!(engine.transpose_hint(&query).is_none());
    engine.set_zhuyin_mode(false);
    engine.set_stroke_mode(true);
    assert!(engine.transpose_hint(&query).is_none());
    engine.set_stroke_mode(false);
    engine.set_nine_key(true);
    assert!(engine.transpose_hint(&query).is_none());
}

#[test]
fn length_case_and_cursor_boundaries_reject_hints() {
    let mut engine = engine_with(&[TARGET]);
    for input in ["asiokuyu", "yasiokuyU", "yasiokuyu'", &"a".repeat(25)] {
        engine.set_input(input);
        assert!(
            engine.transpose_hint(&engine.query().unwrap()).is_none(),
            "{input}"
        );
    }
    // 光标在中间时 scope 只是前一段，不是整串换位。
    engine.set_input("yasiokuyu");
    assert!(engine.transpose_hint(&engine.query().unwrap()).is_some());
    engine.move_cursor_left();
    assert!(engine.transpose_hint(&engine.query().unwrap()).is_none());
}
