//! 误选撤销：只删掉上屏词的尾部、接着补选同首字母的词（你比我 → 帮我）。

use super::*;

#[test]
fn deleting_the_tail_of_a_phrase_and_replacing_it_demotes_the_wrong_word() {
    let dict = Dictionary::parse(
        "你\tni\t1000\n比\tbi\t800\n我\two\t900\n你比我\tni bi wo\t9000\n帮我\tbang wo\t5000\n比我\tbi wo\t10000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dict).with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_input("nibiwo");
    let items = engine.query().unwrap().candidates.items;
    let texts: Vec<String> = items.iter().map(|c| c.text.clone()).collect();
    let candidate = items
        .into_iter()
        .find(|c| c.text == "你比我")
        .unwrap_or_else(|| panic!("你比我 not in {texts:?}"));
    engine.commit(&candidate);
    // 只删掉尾部「比我」，保留「你」
    engine.note_backspace();
    engine.note_backspace();
    engine.set_input("bw");
    let before: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .iter()
        .map(|c| c.text.clone())
        .collect();
    assert_eq!(
        before.first().map(String::as_str),
        Some("比我"),
        "{before:?}"
    );
    engine.set_input("bangwo");
    let replacement = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "帮我")
        .expect("帮我 should be a candidate for bangwo");
    engine.commit(&replacement);
    // 记在字面输入键上（引擎拿不到应用里剩下的「你」），排序真的读得到
    assert!(
        engine.learner().demotion("bangwo", "比我") >= 1,
        "the deleted suffix should be demoted for the same input"
    );
    assert!(
        engine.learner().demotion("bw", "比我") >= 1,
        "the abbreviated input should be demoted too"
    );
    engine.set_input("bw");
    let after: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .iter()
        .map(|c| c.text.clone())
        .collect();
    let chosen = after.iter().position(|text| text == "帮我").unwrap();
    let wrong = after.iter().position(|text| text == "比我").unwrap();
    assert!(chosen < wrong, "帮我 should now rank above 比我: {after:?}");
}
