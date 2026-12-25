//! 常见错音容错与正音标注的端到端测试：排序边界、屏蔽学习、拼写纠错共存、双拼 / 九宫格 / 繁体与随包真表。

use std::sync::{Arc, Mutex};

use crate::Candidate;
use crate::dictionary::Dictionary;
use crate::engine::{Engine, Learner, SkippedDelta};
use crate::misreading::MisreadingTable;
use crate::nine_key::Keypad;
use crate::shuangpin::Scheme;
use crate::traditional::TraditionalVariant;

const DICT: &str = "\
比赛\tbi sai\t50000
鼻塞\tbi se\t8000
闭塞\tbi se\t2000
丰满\tfeng man\t10000
藤蔓\tteng wan\t4000
大腹便便\tda fu pian pian\t1500
奇偶校验\tji ou jiao yan\t1200
一举歼灭\tyi ju jian mie\t3000
腾\tteng\t9000
满\tman\t8000
比\tbi\t20000
赛\tsai\t5000
大\tda\t30000
夫\tfu\t8000
便\tbian\t9000
";

const TABLE: &str = "\
藤蔓\tteng man\tteng2 wan4\t1\twàn\t说明
闭塞\tbi sai\tbi4 se4\t1\tsè\t说明
鼻塞\tbi sai\tbi2 se4\t1\tsè\t说明
大腹便便\tda fu bian bian\tda4 fu4 pian2 pian2\t2,3\tpián,pián\t说明
奇偶校验\tqi ou xiao yan\tji1 ou3 jiao4 yan4\t0,2\tjī,jiào\t说明
一举歼灭\tyi ju qian mie\tyi1 ju3 jian1 mie4\t2\tjiān\t说明
";

#[derive(Default)]
struct SpyState {
    recorded: Vec<String>,
    choices: Vec<(String, String, String)>,
    skipped: Vec<(String, String)>,
}

struct SpyLearner(Arc<Mutex<SpyState>>);

impl Learner for SpyLearner {
    fn record(&mut self, candidate: &Candidate) {
        self.0.lock().unwrap().recorded.push(candidate.text.clone());
    }

    fn weight(&self, text: &str) -> u32 {
        self.0
            .lock()
            .unwrap()
            .recorded
            .iter()
            .filter(|w| w.as_str() == text)
            .count() as u32
    }

    fn record_choice(&mut self, input: &str, reading: &str, text: &str) {
        self.0.lock().unwrap().choices.push((
            input.to_owned(),
            reading.to_owned(),
            text.to_owned(),
        ));
    }

    fn choice_weight(&self, input: &str, text: &str) -> u32 {
        self.0
            .lock()
            .unwrap()
            .choices
            .iter()
            .filter(|(k, _, w)| k == input && w == text)
            .count() as u32
    }

    fn penalize_skipped(&mut self, input: &str, text: &str) -> SkippedDelta {
        self.0
            .lock()
            .unwrap()
            .skipped
            .push((input.to_owned(), text.to_owned()));
        SkippedDelta {
            choice_delta: 1,
            count_delta: 0,
            prev_last_used: 0,
        }
    }
}

fn engine_with_misreadings() -> (Engine, Arc<Mutex<SpyState>>) {
    let state = Arc::new(Mutex::new(SpyState::default()));
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_learner(Box::new(SpyLearner(Arc::clone(&state))));
    engine.set_misreadings(MisreadingTable::parse(TABLE).unwrap());
    (engine, state)
}

#[test]
fn valid_high_frequency_word_stays_first_and_multi_hits_follow_dict_freq() {
    let (mut engine, _) = engine_with_misreadings();
    engine.set_input("bisai");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "比赛");
    assert!(!items[0].is_misreading());
    // 鼻塞(8000) 排在 闭塞(2000) 前，且两者都严格排在 比赛 之后
    assert_eq!(items[1].text, "鼻塞", "items={items:?}");
    assert_eq!(items[1].display_text(), "鼻塞(sè)");
    assert_eq!(items[2].text, "闭塞");
    assert_eq!(items[2].display_text(), "闭塞(sè)");
}

#[test]
fn tengman_appears_despite_spelling_correction_and_formats_inline() {
    let (mut engine, _) = engine_with_misreadings();
    engine.set_input("tengman");
    let items = engine.query().unwrap().candidates.items;
    assert_ne!(items[0].text, "藤蔓");
    let hit = items
        .iter()
        .position(|c| c.text == "藤蔓")
        .expect("命中藤蔓");
    assert_eq!(hit, 1, "无合法整词时排在第 2 位：{items:?}");
    assert_eq!(items[hit].display_text(), "藤蔓(wàn)");
}

#[test]
fn multi_char_misreadings_format_every_wrong_char_inline() {
    let (mut engine, _) = engine_with_misreadings();
    engine.set_input("dafubianbian");
    let items = engine.query().unwrap().candidates.items;
    let bian = items
        .iter()
        .find(|c| c.text == "大腹便便")
        .expect("大腹便便");
    assert_eq!(bian.display_text(), "大腹便(pián)便(pián)");

    engine.set_input("qiouxiaoyan");
    let items = engine.query().unwrap().candidates.items;
    let qiou = items
        .iter()
        .find(|c| c.text == "奇偶校验")
        .expect("奇偶校验");
    assert_eq!(qiou.display_text(), "奇(jī)偶校(jiào)验");
}

#[test]
fn committing_misreading_never_teaches_learner_or_penalizes_lead() {
    let (mut engine, state) = engine_with_misreadings();
    // 先在 bisai 下选一次 比赛，确保后续跳过首位会触发 Skip Decay 检查
    engine.set_input("bisai");
    let lead = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(engine.commit(&lead), "比赛");
    state.lock().unwrap().recorded.clear();
    state.lock().unwrap().choices.clear();
    state.lock().unwrap().skipped.clear();

    // 再输入 bisai 选错音候选「鼻塞」：上屏纯文本，不写学习器，不惩罚「比赛」
    engine.set_input("bisai");
    let items = engine.query().unwrap().candidates.items;
    let bise = items[1].clone();
    assert_eq!(bise.text, "鼻塞");
    assert_eq!(engine.commit(&bise), "鼻塞");
    assert!(engine.composition().is_empty());

    let spy = state.lock().unwrap();
    assert!(spy.recorded.is_empty(), "不应记词频：{:?}", spy.recorded);
    assert!(spy.choices.is_empty(), "不应记错音选择：{:?}", spy.choices);
    assert!(
        spy.skipped.is_empty(),
        "不应惩罚首位合法词：{:?}",
        spy.skipped
    );
    drop(spy);

    // 再次输入 bisai，首选仍是 比赛
    engine.set_input("bisai");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "比赛");
}

/// 模糊音已经把目标词排在前面时，错音表只加标注，不动次序。
#[test]
fn word_already_leading_through_fuzzy_match_keeps_its_place() {
    let (mut engine, _) = engine_with_misreadings();
    engine
        .set_misreadings(MisreadingTable::parse("比赛\tbi shai\tbi3 sai4\t1\tsài\t说明").unwrap());
    engine.set_fuzzy(crate::FuzzyRules {
        s_sh: true,
        ..Default::default()
    });
    engine.set_input("bishai");
    let on = engine.query().unwrap().candidates.items;
    engine.set_misreading_correction(false);
    engine.set_input("bishai");
    let off = engine.query().unwrap().candidates.items;
    assert_eq!(on[0].display_text(), "比赛(sài)");
    let texts = |items: &[Candidate]| items.iter().map(|c| c.text.clone()).collect::<Vec<_>>();
    assert_eq!(texts(&on), texts(&off));
}

#[test]
fn switch_off_disables_misreading_candidates() {
    let (mut engine, _) = engine_with_misreadings();
    engine.set_misreading_correction(false);
    engine.set_input("tengman");
    let items = engine.query().unwrap().candidates.items;
    assert!(!items.iter().any(|c| c.text == "藤蔓"));
}

#[test]
fn shuangpin_and_nine_key_hit_misreadings() {
    // 小鹤双拼：tg=teng, mj=man
    let (mut engine, _) = engine_with_misreadings();
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_input("tgmj");
    let items = engine.query().unwrap().candidates.items;
    let hit = items
        .iter()
        .find(|c| c.text == "藤蔓")
        .expect("双拼命中藤蔓");
    assert_eq!(hit.display_text(), "藤蔓(wàn)");

    // 九宫格：tengman
    let (mut engine, _) = engine_with_misreadings();
    engine.set_nine_key(true);
    engine.set_input(&Keypad::Nine.codes("tengman"));
    let items = engine.query().unwrap().candidates.items;
    let hit = items
        .iter()
        .find(|c| c.text == "藤蔓")
        .expect("九宫格命中藤蔓");
    assert_eq!(hit.display_text(), "藤蔓(wàn)");
}

#[test]
fn traditional_output_preserves_inline_mark_and_commits_traditional() {
    let (mut engine, _) = engine_with_misreadings();
    engine.set_traditional(TraditionalVariant::Standard);
    engine.set_input("yijuqianmie");
    let items = engine.query().unwrap().candidates.items;
    let hit = items
        .iter()
        .find(|c| c.is_misreading())
        .expect("繁体下命中一舉殲滅");
    assert_eq!(hit.text, "一舉殲滅");
    assert_eq!(hit.display_text(), "一舉殲(jiān)滅");
    assert_eq!(engine.commit(hit), "一舉殲滅");
}

#[test]
fn bundled_misreadings_tsv_loads_cleanly() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/generated/misreadings.tsv");
    if !path.is_file() {
        return;
    }
    let text = std::fs::read_to_string(&path).expect("read misreadings.tsv");
    let table = MisreadingTable::parse(&text).expect("parse misreadings.tsv");
    assert!(table.len() > 1500, "unexpected row count: {}", table.len());
    assert_eq!(table.lookup_syllables(&["teng", "man"])[0].word, "藤蔓");
    assert_eq!(
        table.lookup_syllables(&["yi", "qiu", "zhi", "hao"])[0].word,
        "一丘之貉"
    );
    assert_eq!(
        table.lookup_syllables(&["yi", "qiu", "zhi", "luo"])[0].word,
        "一丘之貉"
    );
}
