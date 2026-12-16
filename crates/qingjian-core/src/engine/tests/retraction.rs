//! 误选撤销：删掉上屏词的尾部、补选另一个词（你比我 → 帮我）时，
//! 只有当初敲的那段键本来也能打出新选的词才算选错；整词删掉后换短词不算。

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

fn tracking_engine() -> (Engine, Arc<Mutex<Vec<String>>>) {
    let dict = Dictionary::parse(
        "你\tni\t1000\n比\tbi\t800\n我\two\t900\n你比我\tni bi wo\t9000\n帮我\tbang wo\t5000\n比我\tbi wo\t10000\n今天\tjin tian\t9000\n天\ttian\t5000\n",
    )
    .unwrap();
    let log = Arc::new(Mutex::new(Vec::new()));
    let learner = TrackingLearner { log: log.clone() };
    let engine = Engine::new(dict).with_learner(Box::new(learner));
    (engine, log)
}

fn commit_text(engine: &mut Engine, input: &str, text: &str) {
    engine.set_input(input);
    let items = engine.query().unwrap().candidates.items;
    let texts: Vec<String> = items.iter().map(|c| c.text.clone()).collect();
    let candidate = items
        .into_iter()
        .find(|c| c.text == text)
        .unwrap_or_else(|| panic!("{text} not in {texts:?} for {input}"));
    engine.commit(&candidate);
}

#[test]
fn abbreviation_tail_replacement_retracts_the_wrong_pick() {
    // 只删掉尾部「比我」，保留「你」；`bw` 本来也能打出「帮我」，再打 `bw` 或 `bangwo` 都算选错
    for input in ["bw", "bangwo"] {
        let (mut engine, log) = tracking_engine();
        commit_text(&mut engine, "nbw", "你比我");
        engine.note_backspace();
        engine.note_backspace();
        commit_text(&mut engine, input, "帮我");

        let log = log.lock().unwrap();
        assert!(
            log.iter().any(|entry| entry == "unchoice nbw 你比我"),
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
}

#[test]
fn full_pinyin_tail_replacement_is_not_a_wrong_pick() {
    let (mut engine, log) = tracking_engine();
    commit_text(&mut engine, "nibiwo", "你比我");
    engine.note_backspace();
    engine.note_backspace();
    commit_text(&mut engine, "bangwo", "帮我");

    let log = log.lock().unwrap();
    assert!(
        !log.iter().any(|entry| entry == "unchoice nibiwo 你比我"),
        "`biwo` 打不出「帮我」，是换了说法，不该退: {log:?}"
    );
    assert!(
        !log.iter()
            .any(|entry| entry.starts_with("transition 你 -> 帮我")),
        "不该记「你 → 帮我」: {log:?}"
    );
}

#[test]
fn deleting_the_tail_and_picking_the_same_word_again_does_not_retract() {
    // `nbw` 删掉「比我」再打 `bw` 选回「比我」：原来的词又打回来了，说明当初没选错
    let (mut engine, log) = tracking_engine();
    commit_text(&mut engine, "nbw", "你比我");
    engine.note_backspace();
    engine.note_backspace();
    commit_text(&mut engine, "bw", "比我");

    let log = log.lock().unwrap();
    assert!(
        !log.iter().any(|entry| entry.starts_with("unchoice")),
        "选回同一个词不该退掉原来的学习: {log:?}"
    );
    assert!(
        !log.iter()
            .any(|entry| entry.starts_with("transition 你 ->")),
        "选回同一个词不该走替换路径把「你」记成前文: {log:?}"
    );
}

#[test]
fn deleting_one_char_of_the_tail_and_picking_it_back_does_not_retract() {
    // `jt` 出了「今天」，只删「天」再打 `tian` 选回「天」：同一回事
    let (mut engine, log) = tracking_engine();
    commit_text(&mut engine, "jt", "今天");
    engine.note_backspace();
    commit_text(&mut engine, "tian", "天");

    let log = log.lock().unwrap();
    assert!(
        !log.iter()
            .any(|entry| entry.starts_with("unchoice") && entry.contains("今天")),
        "只删「天」再选回「天」不该退掉「今天」: {log:?}"
    );
    assert!(
        !log.iter()
            .any(|entry| entry.starts_with("transition 今 ->")),
        "只删「天」再选回「天」不该走替换路径把「今」记成前文: {log:?}"
    );
}

#[test]
fn deleting_the_whole_word_for_a_shorter_one_does_not_retract() {
    for input in ["jintian", "jt"] {
        let (mut engine, log) = tracking_engine();
        commit_text(&mut engine, input, "今天");
        engine.note_backspace();
        engine.note_backspace();
        commit_text(&mut engine, "tian", "天");

        let log = log.lock().unwrap();
        assert!(
            !log.iter()
                .any(|entry| entry.starts_with("unchoice") && entry.contains("今天")),
            "`{input}` 打不出单独一个「天」，不该退掉「今天」: {log:?}"
        );
    }
}
