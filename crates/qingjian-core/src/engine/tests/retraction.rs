//! 误选撤销：只删掉上屏词的尾部、接着补选同首字母的词（你比我 → 帮我）。

use std::sync::{Arc, Mutex};

use super::*;
use crate::sentence::Context;

/// 记下学习调用顺序的假学习器，用来确认「退掉错选那次」而不是「压低被删的词」。
struct TrackingLearner {
    log: Arc<Mutex<Vec<String>>>,
}

impl Learner for TrackingLearner {
    fn record(&mut self, _candidate: &Candidate) {}

    fn weight(&self, _text: &str) -> u32 {
        0
    }

    fn record_choice(&mut self, input: &str, _reading: &str, text: &str) {
        self.log
            .lock()
            .unwrap()
            .push(format!("choice {input} {text}"));
    }

    fn choice_weight(&self, _input: &str, _text: &str) -> u32 {
        0
    }

    fn unrecord_choice(&mut self, input: &str, _reading: &str, text: &str) {
        self.log
            .lock()
            .unwrap()
            .push(format!("unchoice {input} {text}"));
    }

    fn record_transition(&mut self, context: Context<'_>, word: &str, times: u32) {
        self.log.lock().unwrap().push(format!(
            "transition {} -> {word} x{times}",
            context.previous.unwrap_or("^")
        ));
    }

    fn demote(&mut self, input: &str, text: &str) {
        self.log
            .lock()
            .unwrap()
            .push(format!("demote {input} {text}"));
    }
}

#[test]
fn deleting_the_tail_of_a_phrase_and_replacing_it_retracts_the_wrong_pick() {
    let dict = Dictionary::parse(
        "你\tni\t1000\n比\tbi\t800\n我\two\t900\n你比我\tni bi wo\t9000\n帮我\tbang wo\t5000\n比我\tbi wo\t10000\n",
    )
    .unwrap();
    let log = Arc::new(Mutex::new(Vec::new()));
    let learner = TrackingLearner { log: log.clone() };
    let mut engine = Engine::new(dict).with_learner(Box::new(learner));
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

    let log = log.lock().unwrap();
    assert!(
        log.iter().any(|entry| entry == "unchoice nibiwo 你比我"),
        "错选那次的选择记录要退掉: {log:?}"
    );
    assert!(
        log.iter()
            .any(|entry| entry.starts_with("transition 你 -> 帮我")),
        "要记下「你 → 帮我」: {log:?}"
    );
    assert!(
        !log.iter().any(|entry| entry.starts_with("demote")),
        "被删的词不做全局降权: {log:?}"
    );
}
