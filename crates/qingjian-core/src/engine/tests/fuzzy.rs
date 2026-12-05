//! 模糊音：切分要认「不是音节、但按规则等于某个音节」的写法（#1125）。

use super::*;

use crate::fuzzy::FuzzyRules;

/// 只有「状态」：`zhuang tai`。`zuang` 本身不是音节，开了 z-zh 才是 `zhuang` 的写法。
const SAMPLE: &str = "状态\tzhuang tai\t9000\n";

fn engine(rules: FuzzyRules) -> Engine {
    let mut engine = Engine::new(Dictionary::parse(SAMPLE).unwrap());
    engine.set_fuzzy(rules);
    engine
}

fn typed(rules: FuzzyRules, input: &str) -> Query {
    let mut engine = engine(rules);
    engine.set_input(input);
    engine.query().unwrap()
}

#[test]
fn a_syllable_typed_in_its_fuzzy_form_is_not_split() {
    let query = typed(
        FuzzyRules {
            z_zh: true,
            ..FuzzyRules::default()
        },
        "zuangtai",
    );
    assert!(
        query
            .candidates
            .items
            .iter()
            .any(|item| item.text == "状态"),
        "zuangtai 应能出「状态」，实际：{:?}",
        query
            .candidates
            .items
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>()
    );
    // 按两个音节读数，不是 `zu ang tai`
    assert_eq!(query.marked_text(), "zuang'tai");
}

#[test]
fn without_the_rule_the_typed_letters_stay_three_syllables() {
    let query = typed(FuzzyRules::default(), "zuangtai");
    assert!(
        !query
            .candidates
            .items
            .iter()
            .any(|item| item.text == "状态")
    );
    assert_eq!(query.marked_text(), "zu'ang'tai");
}
