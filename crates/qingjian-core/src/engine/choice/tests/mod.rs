//! 选词模型重排的测试：共用的假模型在这里，用例按主题分文件。

mod alignment;
mod compose;
mod decoder;
mod learned;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use qingjian_dictionary::Dictionary;

use super::*;

/// 假选词模型：每条都盖住整段，偏爱某个文本。
struct Prefers(&'static str);

impl ChoiceModel for Prefers {
    fn align(&self, _keys: &str, _syllables: &[String]) -> Option<Vec<u32>> {
        Some(vec![1])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        texts
            .iter()
            .map(|t| if *t == self.0 { 100.0 } else { 0.0 })
            .collect()
    }
}

fn first_texts(engine: &Engine) -> Vec<String> {
    let query = engine.query().unwrap();
    query
        .candidates
        .items
        .iter()
        .take(2)
        .map(|c| c.text.clone())
        .collect()
}

#[test]
fn choice_waits_for_the_shell_then_moves_the_pick_up() {
    let mut engine =
        Engine::new(Dictionary::parse("开发\tkai fa\t9000\n开罚\tkai fa\t10\n").unwrap());
    engine.set_choice_model(Some(Arc::new(Prefers("开罚"))));
    for c in "kaifa".chars() {
        engine.push(c);
    }
    assert_eq!(first_texts(&engine), ["开发", "开罚"]);
    assert!(engine.rescoring_pending());
    // 先出字（这个模型出不了，记下不再算），重查后再给新的一页打分
    settle(&mut engine);
    assert_eq!(first_texts(&engine), ["开罚", "开发"]);
    assert!(!engine.rescoring_pending());
    let note = engine.last_choice.get().expect("排过这页");
    assert_eq!((note.from, note.ctx, note.app), (1, 0, false));
}

fn settle(engine: &mut Engine) {
    let started = Instant::now();
    while engine.rescoring_pending() {
        assert!(engine.request_rescoring());
        while !engine.poll_rescoring() {
            assert!(started.elapsed() < Duration::from_secs(5), "后台没回结果");
            std::thread::sleep(Duration::from_millis(5));
        }
        engine.query().unwrap();
    }
}

#[test]
fn the_shell_is_woken_once_the_result_is_ready() {
    let mut engine =
        Engine::new(Dictionary::parse("开发\tkai fa\t9000\n开罚\tkai fa\t10\n").unwrap());
    // 模型后接上、回调先给，或者反过来，都要叫得到
    let (sender, woken) = std::sync::mpsc::channel();
    engine.set_rescoring_wake(Some(Arc::new(move || {
        let _ = sender.send(());
    })));
    engine.set_choice_model(Some(Arc::new(Prefers("开罚"))));
    for c in "kaifa".chars() {
        engine.push(c);
    }
    engine.query().unwrap();
    assert!(engine.request_rescoring());
    woken
        .recv_timeout(Duration::from_secs(5))
        .expect("结果到了要叫醒壳");
    assert!(engine.poll_rescoring(), "叫醒时结果已经在通道里");
}

/// 假选词模型：像知意一样对齐，音节可以只敲了开头（`su` 对 `sui`，简拼就是这么对上的），偏爱某个文本。
struct PrefixPrefers(Vec<(&'static str, f32)>);

impl ChoiceModel for PrefixPrefers {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        let mut rest = keys;
        let mut units = Vec::new();
        for syllable in syllables {
            let common = rest
                .bytes()
                .zip(syllable.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            if common == 0 {
                return None;
            }
            units.push(2 * common as u32 + u32::from(common == syllable.len()));
            rest = &rest[common..];
        }
        rest.is_empty().then_some(units)
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        texts
            .iter()
            .map(|text| {
                self.0
                    .iter()
                    .find_map(|(candidate, logit)| (text == candidate).then_some(*logit))
                    .unwrap_or(0.0)
            })
            .collect()
    }
}

struct FlatPhraseModel;

impl crate::sentence::PhraseModel for FlatPhraseModel {
    fn score(&self, _context: &str, texts: &[&str]) -> Vec<f64> {
        vec![-12.0; texts.len()]
    }
}

/// 只记选择次数与降权的学习器。
#[derive(Default)]
struct Choices {
    choices: HashMap<String, u32>,
    demotions: HashMap<String, u32>,
}

impl crate::Learner for Choices {
    fn record(&mut self, _candidate: &Candidate) {}

    fn weight(&self, _text: &str) -> u32 {
        0
    }

    fn record_choice(&mut self, input: &str, _reading: &str, text: &str) {
        *self.choices.entry(format!("{input}\t{text}")).or_default() += 1;
    }

    fn choice_weight(&self, input: &str, text: &str) -> u32 {
        self.choices
            .get(&format!("{input}\t{text}"))
            .copied()
            .unwrap_or(0)
    }

    fn demote(&mut self, input: &str, text: &str) {
        *self
            .demotions
            .entry(format!("{input}\t{text}"))
            .or_default() += 1;
    }

    fn demotion(&self, input: &str, text: &str) -> u32 {
        self.demotions
            .get(&format!("{input}\t{text}"))
            .copied()
            .unwrap_or(0)
    }
}

#[test]
fn round2_snapshot_matches_fresh_query_and_invalidates_on_mutations() {
    let dictionary = "开发\tkai fa\t9000\n开罚\tkai fa\t10\n开法\tkai fa\t5\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_choice_model(Some(Arc::new(Prefers("开罚"))));
    engine.set_input("kaifa");

    // Round 0: compose pending (returns None)
    let _ = engine.query().unwrap();
    assert!(engine.request_rescoring());
    while !engine.poll_rescoring() {
        std::thread::sleep(Duration::from_millis(2));
    }
    // Round 1: compose done, score queued, pre-rerank snapshot saved
    let _ = engine.query().unwrap();
    assert!(engine.request_rescoring());
    while !engine.poll_rescoring() {
        std::thread::sleep(Duration::from_millis(2));
    }
    // Round 2: hits snapshot fast path and produces exact same result as a fresh query
    let fast = engine.query().unwrap();
    let fast_scores = engine.last_choice_scores();
    let fast_texts: Vec<String> = fast
        .candidates
        .items
        .iter()
        .map(|c| c.text.clone())
        .collect();
    // Snapshot was consumed once; next query runs full path with cached scores
    let fresh = engine.query().unwrap();
    let fresh_scores = engine.last_choice_scores();
    let fresh_texts: Vec<String> = fresh
        .candidates
        .items
        .iter()
        .map(|c| c.text.clone())
        .collect();
    assert_eq!(fast_texts, fresh_texts);
    assert_eq!(fast_scores, fresh_scores);
    assert_eq!(fast_texts[0], "开罚");

    // Verify blocking a word invalidates any saved snapshot cleanly
    engine.set_blocked_words(vec![crate::BlockedWord::exact("开罚").unwrap()]);
    let after_block = engine.query().unwrap();
    assert!(
        after_block
            .candidates
            .items
            .iter()
            .all(|c| c.text != "开罚")
    );
}

/// 严格对齐的假选词模型：只接受全拼与音节完全一致的输入（模拟真实知意 `InputVocab::align`）。
struct StrictPrefers(&'static str);

impl ChoiceModel for StrictPrefers {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (syllables.concat() == keys).then(|| vec![1; syllables.len()])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        texts
            .iter()
            .map(|t| if *t == self.0 { 100.0 } else { 0.0 })
            .collect()
    }
}

#[test]
fn shuangpin_aligns_decoded_pinyin_for_choice_reranking_and_chosen_long_word() {
    // 小鹤双拼 `kdfa` 解码为 `kaifa`：知意重排应对齐解码后的全拼而非双拼原键 `kdfa`
    let mut engine =
        Engine::new(Dictionary::parse("开发\tkai fa\t9000\n开罚\tkai fa\t10\n").unwrap())
            .with_learner(Box::<Choices>::default());
    engine.set_shuangpin(Some(crate::shuangpin::Scheme::Xiaohe));
    engine.set_choice_model(Some(Arc::new(StrictPrefers("开罚"))));

    engine.set_input("kdfa");
    assert_eq!(first_texts(&engine), ["开发", "开罚"]);
    settle(&mut engine);
    assert_eq!(first_texts(&engine), ["开罚", "开发"]);

    // 3+ 字长词被用户选过后，双拼下同样按解码全拼键保护，不被选词模型翻回
    let mut long_engine = Engine::new(
        Dictionary::parse("为\twei\t90000\n未\twei\t20000\n侵权\tqin quan\t50000\n吗\tma\t90000\n")
            .unwrap(),
    )
    .with_learner(Box::<Choices>::default());
    long_engine.set_shuangpin(Some(crate::shuangpin::Scheme::Xiaohe));
    long_engine.set_choice_model(Some(Arc::new(StrictPrefers("为侵权吗"))));

    // 小鹤：wei=ww, qin=qb, quan=qr, ma=ma
    long_engine.set_input("wwqbqrma");
    let _ = long_engine.query().unwrap();
    settle(&mut long_engine);
    assert_eq!(first_texts(&long_engine)[0], "为侵权吗");

    let alt = long_engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "未侵权吗" && c.kind == CandidateKind::Sentence)
        .unwrap();
    long_engine.commit(&alt);

    long_engine.set_input("wwqbqrma");
    let _ = long_engine.query().unwrap();
    settle(&mut long_engine);
    assert_eq!(first_texts(&long_engine)[0], "未侵权吗");
}
