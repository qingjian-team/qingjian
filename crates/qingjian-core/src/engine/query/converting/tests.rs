use std::sync::Arc;
use std::time::Duration;

use qingjian_dictionary::Dictionary;

use crate::engine::Learner;
use crate::engine::choice::{ChoiceModel, ChoiceTier};
use crate::{CandidateKind, Engine};

struct Prefers(&'static str);

impl ChoiceModel for Prefers {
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

struct StaticUserWords(Dictionary);

impl Learner for StaticUserWords {
    fn record(&mut self, _candidate: &crate::Candidate) {}
    fn weight(&self, _text: &str) -> u32 {
        0
    }
    fn user_words(&self) -> Option<&Dictionary> {
        Some(&self.0)
    }
}

fn settle(engine: &mut Engine) {
    let started = std::time::Instant::now();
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
fn three_syllable_sentences_offer_alternates_and_rerank_with_choice_model() {
    let dict = Dictionary::parse(
        "陈\tchen\t50000\n趁\tchen\t15000\n沉\tchen\t12000\n后台\thou tai\t60000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dict);
    engine.set_input("chenhoutai");
    let sentences: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text)
        .collect();
    assert!(sentences.len() >= 2, "{sentences:?}");
    assert_eq!(sentences[0], "陈后台");
    assert!(sentences.contains(&"趁后台".to_owned()), "{sentences:?}");

    engine.set_choice_model(Some(Arc::new(Prefers("趁后台"))));
    let _ = engine.query().unwrap();
    settle(&mut engine);
    let top = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(top.text, "趁后台");
}

#[test]
fn sentence_display_limit_declines_with_length_while_keeping_choice_pool() {
    let dict = Dictionary::parse("是\tshi\t1000\n时\tshi\t800\n事\tshi\t600\n").unwrap();
    let mut engine = Engine::new(dict);

    // 5 音节前台最多 2 条整句
    engine.set_input("shishishishishi");
    let five: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text)
        .collect();
    assert_eq!(five.len(), 2, "{five:?}");

    // 7 音节前台最多 2 条整句，但后台接知意时仍可从多路径里把第 2 位之外的整句重排到第 1 位
    engine.set_choice_model(Some(Arc::new(Prefers("是是时是是是是"))));
    engine.set_choice_tier(ChoiceTier::Accurate);
    engine.set_input("shishishishishishishi");
    let before = engine.query().unwrap().candidates.items;
    let before_sentences: Vec<&str> = before
        .iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(before_sentences.len(), 2, "{before_sentences:?}");
    assert!(
        !before_sentences.contains(&"是是时是是是是"),
        "重排前目标整句应在第 2 位之外: {before_sentences:?}"
    );
    assert_eq!(
        before[2].kind,
        CandidateKind::Chinese,
        "第 3 位应立刻露出拆句词"
    );

    settle(&mut engine);
    let after = engine.query().unwrap().candidates.items;
    let after_sentences: Vec<&str> = after
        .iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(after_sentences.len(), 2, "{after_sentences:?}");
    assert_eq!(after[0].text, "是是时是是是是");
}

#[test]
fn static_alternate_drops_much_weaker_sentence() {
    // 第 2 条路径落后超过 STATIC_ALTERNATE_SCORE_MARGIN (4.5 nat) 时不应挤占词级候选
    let dict = Dictionary::parse("陈\tchen\t100000\n侲\tchen\t1\n后台\thou tai\t60000\n").unwrap();
    let mut engine = Engine::new(dict);
    engine.set_input("chenhoutai");
    let sentences: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text)
        .collect();
    assert_eq!(sentences, ["陈后台"]);
}

#[test]
fn user_word_single_node_does_not_kill_real_sentence_alternates() {
    let dict = Dictionary::parse(
        "刚\tgang\t50000\n忘\twang\t40000\n说了\tshuo le\t60000\n钢网\tgang wang\t2000\n",
    )
    .unwrap();
    let user_words = Dictionary::parse("钢网说了\tgang wang shuo le\t100000\n").unwrap();
    let mut engine = Engine::new(dict).with_learner(Box::new(StaticUserWords(user_words)));
    engine.set_input("gangwangshuole");
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(4)
        .map(|c| c.text)
        .collect();
    assert_eq!(texts[0], "钢网说了", "{texts:?}");
    assert_eq!(texts[1], "刚忘说了", "误学自造词不得蒸发真整句：{texts:?}");

    // 接入知意后，真整句与用户词同台竞争，可被上下文翻到首位
    engine.set_choice_model(Some(Arc::new(Prefers("刚忘说了"))));
    let _ = engine.query().unwrap();
    settle(&mut engine);
    let top = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(top.text, "刚忘说了");
}

#[test]
fn choice_window_keeps_trailing_whole_word_behind_sentence_pool() {
    // Balanced 档 window = 9：16 条整句排在前面时，紧随其后的全覆盖词库词不得被挤出重排窗口
    let dict = Dictionary::parse(
        "不\tbu\t90000\n补\tbu\t80000\n部\tbu\t70000\n许\txu\t90000\n须\txu\t80000\n呀\tya\t90000\n压\tya\t80000\n亚\tya\t70000\n不需要\tbu xu yao\t95000\n",
    )
    .unwrap();
    struct PrefersPrefixWord;
    impl ChoiceModel for PrefersPrefixWord {
        fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
            if syllables.concat() == keys || (keys == "buxuya" && syllables == ["bu", "xu", "yao"])
            {
                Some(vec![1; syllables.len()])
            } else {
                None
            }
        }
        fn letter_units(&self, _keys: &str) -> Vec<u32> {
            vec![1]
        }
        fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
            texts
                .iter()
                .map(|t| if *t == "不需要" { 100.0 } else { 0.0 })
                .collect()
        }
    }
    let mut engine = Engine::new(dict);
    engine.set_choice_model(Some(Arc::new(PrefersPrefixWord)));
    engine.set_choice_tier(ChoiceTier::Balanced);
    engine.set_input("buxuya");
    let _ = engine.query().unwrap();
    settle(&mut engine);
    let top = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(
        top.text, "不需要",
        "Balanced 档不应因整句重排池挤掉词库全覆盖补全词"
    );
}

#[test]
fn personal_ngram_boost_on_lead_does_not_prune_valid_static_alternate() {
    struct BoostedNgramLearner {
        ngram: crate::sentence::UserNgram,
    }
    impl Learner for BoostedNgramLearner {
        fn record(&mut self, _candidate: &crate::Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn user_ngram(&self) -> Option<&crate::sentence::UserNgram> {
            Some(&self.ngram)
        }
    }

    // 「陈」和「趁」静态词频接近，「后台」共用词尾；给「陈 → 后台」加上强个人 n-gram 后，
    // 「陈后台」总分远高于「趁后台」（> 4.5 nat），但静态分差仍很小，不得把「趁后台」裁掉。
    let dict =
        Dictionary::parse("陈\tchen\t50000\n趁\tchen\t20000\n后台\thou tai\t60000\n").unwrap();
    let mut ngram = crate::sentence::UserNgram::default();
    ngram.record_times(
        crate::sentence::Context {
            previous: None,
            earlier: None,
        },
        "陈",
        50,
    );
    ngram.record_times(
        crate::sentence::Context {
            previous: Some("陈"),
            earlier: None,
        },
        "后台",
        50,
    );
    let mut engine = Engine::new(dict).with_learner(Box::new(BoostedNgramLearner { ngram }));
    engine.set_input("chenhoutai");
    let sentences: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text)
        .collect();
    assert_eq!(sentences.first().map(String::as_str), Some("陈后台"));
    assert!(
        sentences.iter().any(|text| text == "趁后台"),
        "首条整句的个人 n-gram 加成不得把静态合理的备选整句裁掉: {sentences:?}"
    );
}

#[test]
fn trailing_single_initial_user_word_does_not_vaporize_sentence() {
    // 末尾只敲到落单声母（`gangwangshuol`）且仅命中用户自造词时不得早退，
    // 仍应继续生成真整句「刚忘说了」放在前排，避免用户词蒸发真整句。
    let dict = Dictionary::parse(
        "刚\tgang\t50000\n忘\twang\t40000\n说了\tshuo le\t60000\n钢网\tgang wang\t2000\n",
    )
    .unwrap();
    let user_words = Dictionary::parse("钢网说了\tgang wang shuo le\t100\n").unwrap();
    let mut engine = Engine::new(dict).with_learner(Box::new(StaticUserWords(user_words)));

    engine.set_input("gangwangshuol");
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(5)
        .map(|c| c.text)
        .collect();
    assert!(
        texts.iter().any(|text| text == "钢网说了"),
        "用户自造词仍应保留: {texts:?}"
    );
    assert!(
        texts.iter().take(2).any(|text| text == "刚忘说了"),
        "末尾落单声母下仅命中用户自造词时不得蒸发真整句「刚忘说了」: {texts:?}"
    );
}
