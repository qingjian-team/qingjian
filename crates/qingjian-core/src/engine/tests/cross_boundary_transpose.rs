//! 全拼跨音节换位备选的展示、上屏和学习。

use super::{CountingLearner, HashMap};
use crate::sentence::{GenerationMode, LanguageModel, SentenceScorer};
use crate::{CandidateKind, Engine};
use qingjian_dictionary::Dictionary;

const WORDS: &str = concat!(
    "在\tzai\t1000\n藜麦\tli mai\t1000\n金泰\tjin tai\t1000\n明台\tming tai\t1000\n",
    "里面\tli mian\t1000\n在里面\tzai li mian\t1000\n今天\tjin tian\t1000\n明天\tming tian\t1000\n",
    "那\tna\t1000\n啊\ta\t1000\n",
);

struct Model(f64);

impl LanguageModel for Model {
    fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
        match word {
            "在" | "啊" => Some(-2.0),
            "里面" | "在里面" | "今天" | "明天" => Some(self.0),
            "藜麦" | "金泰" | "明台" => Some(-9.0),
            "那" => Some(-5.0),
            "在理" | "买纳" => Some(-7.0),
            "在离麦纳" => Some(-13.0),
            _ => Some(-10.0),
        }
    }
}

fn engine(words: &str, model: Model, counts: HashMap<String, u32>) -> Engine {
    Engine::new(Dictionary::parse(words).unwrap())
        .with_language_model(Box::new(model))
        .with_learner(Box::new(CountingLearner(counts)))
}

#[test]
fn boundary_transpositions_are_alternates_and_consume_the_right_keys() {
    for (input, word, sentence, typed, intended, short) in [
        ("limaina", "里面", "里面啊", "main", "mian", "mai"),
        ("zailimaina", "在里面", "在里面啊", "main", "mian", "mai"),
        ("mingtaina", "明天", "明天啊", "tain", "tian", "tai"),
        ("jintaina", "今天", "今天啊", "tain", "tian", "tai"),
    ] {
        let mut engine = engine(WORDS, Model(-3.0), HashMap::new());
        engine.set_input(input);
        let query = engine.query().unwrap();
        assert!(query.correction.is_none(), "{input}");
        assert_ne!(query.candidates.items[0].text, sentence, "{input}");
        let alternate = query.candidates.items[1].clone();
        assert_eq!(alternate.text, sentence, "{input}");
        assert_eq!(alternate.kind, CandidateKind::Sentence);
        let prefix = query
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == word && c.kind == CandidateKind::Chinese)
            .unwrap_or_else(|| panic!("missing prefix candidate {word} for {input}"));

        assert_eq!(engine.commit(&alternate), sentence);
        assert!(engine.composition().is_empty(), "{input}");
        assert_eq!(engine.learner().typo_count(typed, intended), 1, "{input}");
        assert_eq!(engine.learner().typo_count(short, intended), 0, "{input}");
        engine.set_input(input);
        let (consumed, keys) = engine.consumed_by(&prefix);
        assert_eq!(consumed, input.len() - 1, "{input}");
        assert_eq!(keys, &input[..input.len() - 1]);
        engine.commit(&prefix);
        assert_eq!(engine.composition().text(), "a", "{input}");
        assert_eq!(engine.learner().typo_count(typed, intended), 2, "{input}");
        assert_eq!(engine.learner().typo_count(short, intended), 0, "{input}");
        assert!(
            engine
                .query()
                .unwrap()
                .candidates
                .items
                .iter()
                .any(|c| c.text == "啊")
        );
    }
}

#[test]
fn crossing_a_boundary_still_requires_a_score_margin() {
    for (accepted, raw, shown) in [(0, 0, false), (2, 0, true), (2, 1, false)] {
        let counts = HashMap::from([
            ("typo\tmain\tmian".to_owned(), accepted),
            ("limaina\t<raw>".to_owned(), raw),
        ]);
        let mut engine = engine(WORDS, Model(-7.0), counts);
        engine.set_input("limaina");
        let query = engine.query().unwrap();
        assert_eq!(
            query.candidates.items.iter().any(|c| c.text == "里面啊"),
            shown
        );
        assert!(query.correction.is_none());
        if shown {
            engine.set_spelling_correction(false);
            assert!(
                engine
                    .query()
                    .unwrap()
                    .candidates
                    .items
                    .iter()
                    .all(|c| c.text != "里面啊")
            );
        }
    }
}

#[test]
fn known_words_on_both_sides_protect_the_typed_boundary() {
    for words in [
        format!("{WORDS}在理\tzai li\t1000\n买纳\tmai na\t1000\n"),
        format!("{WORDS}在离麦纳\tzai li mai na\t1000\n"),
    ] {
        let mut engine = engine(&words, Model(-3.0), HashMap::new());
        engine.set_input("zailimaina");
        let query = engine.query().unwrap();
        assert!(query.candidates.items.iter().all(|c| c.text != "在里面啊"));
    }
}

#[test]
fn complete_normal_pinyin_has_no_boundary_transpose_alternates() {
    let words = format!(
        "{WORDS}沙比\tsha bi\t1000\n你好啊\tni hao a\t1000\n天安门\ttian an men\t1000\n尴尬\tgan ga\t1000\n\
         方法\tfang fa\t1000\n买卖\tmai mai\t1000\n我想\two xiang\t1000\n吃饭\tchi fan\t1000\n\
         今天\tjin tian\t1000\n天气\ttian qi\t1000\n真好\tzhen hao\t1000\n"
    );
    let mut engine = engine(&words, Model(-3.0), HashMap::new());
    for input in [
        "shabi",
        "nihaoa",
        "tiananmen",
        "ganga",
        "fangfa",
        "maimai",
        "woxiangchifan",
        "jintiantianqizhenhao",
    ] {
        engine.set_input(input);
        let query = engine.query().unwrap();
        assert!(query.correction.is_none(), "{input}");
        assert!(engine.corrected_alternates.borrow().is_empty(), "{input}");
    }
}

/// 验证联合排序给原样词图补分时没有收到纠正备选。
struct Generator;

impl SentenceScorer for Generator {
    fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
        assert!(!texts.contains(&"里面啊"));
        vec![-1.0; texts.len()]
    }

    fn generate_scored(
        &self,
        _context: &str,
        _keys: &str,
        _mode: GenerationMode,
        _beam: usize,
        _max_chars: usize,
    ) -> Vec<(String, f64)> {
        vec![("李麦纳".to_owned(), -0.1)]
    }

    fn generates(&self) -> bool {
        true
    }
}

#[test]
fn a_generator_keeps_its_slot_ahead_of_the_boundary_transpose() {
    let mut engine = engine(WORDS, Model(-3.0), HashMap::new()).with_sentence_scorer(
        Box::new(Generator),
        None,
        None,
        None,
    );
    engine.set_input("limaina");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[1].text, "李麦纳");
    assert_eq!(query.candidates.items[2].text, "里面啊");
}
