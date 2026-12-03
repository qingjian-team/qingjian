//! 简拼：同一个输入串下最近连选过同一个中文词时，下次它排最前；只选一次、被降权都不行。
//!
//! 全部走上屏：不直接往 `RecentPicks` 里塞记录，否则词的选择次数都是 0，
//! 「翻过选过更多次的旧词」这一点就测不到。

use super::*;

fn engine() -> Engine {
    let dict = Dictionary::parse("可能\tke neng\t100\n困难\tkun nan\t9000\n").unwrap();
    Engine::new(dict).with_learner(Box::new(CountingLearner(HashMap::new())))
}

fn commit(engine: &mut Engine, input: &str, word: &str) {
    engine.set_input(input);
    let candidate = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == word)
        .unwrap_or_else(|| panic!("{word} not offered for {input}"));
    engine.commit(&candidate);
}

fn first(engine: &mut Engine, input: &str) -> String {
    engine.set_input(input);
    engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .next()
        .map(|c| c.text)
        .unwrap_or_default()
}

#[test]
fn recent_abbreviation_picks_beat_older_picks() {
    let mut engine = engine();
    for _ in 0..5 {
        commit(&mut engine, "kn", "困难");
    }
    assert_eq!(
        engine.recent_picks.abbrev_streak("kn", "困难"),
        5,
        "连选五次都算在最近的连续记录里"
    );
    commit(&mut engine, "kn", "可能");
    assert_eq!(first(&mut engine, "kn"), "困难", "只改选一次不翻旧账");

    commit(&mut engine, "kn", "可能");
    assert_eq!(
        engine.recent_picks.abbrev_streak("kn", "可能"),
        2,
        "两次上屏都要记进简拼表"
    );
    assert_eq!(
        engine.recent_picks.abbrev_streak("kn", "困难"),
        0,
        "旧词不该再有连续记录"
    );
    assert_eq!(
        first(&mut engine, "kn"),
        "可能",
        "连选两次要翻过选过 5 次的旧词"
    );
}

#[test]
fn demoted_word_is_not_lifted_by_recent_picks() {
    let mut engine = engine();
    for _ in 0..5 {
        commit(&mut engine, "kn", "困难");
    }
    commit(&mut engine, "kn", "可能");
    commit(&mut engine, "kn", "可能");
    engine.learner_mut().demote("kn", "可能");
    assert_eq!(
        first(&mut engine, "kn"),
        "困难",
        "手动降权之后最近选择不能再把它顶回第一"
    );
}
