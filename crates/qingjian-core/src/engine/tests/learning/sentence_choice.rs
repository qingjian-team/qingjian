//! 整句的选择记忆：只有另挑备选整句才按自选权重学，学到的整句删得掉。

use super::*;

/// 4 音节出两条整句：为侵权吗 排第一、为侵权嘛 是备选。
struct AltModel;

impl sentence::LanguageModel for AltModel {
    fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
        match (previous, word) {
            (None, "为") => Some(-1.0),
            (Some("为"), "侵权") => Some(-1.0),
            (Some("侵权"), "吗") => Some(-1.0),
            (Some("侵权"), "嘛") => Some(-2.5),
            _ => None,
        }
    }
}

#[test]
fn a_learned_alternate_sentence_can_be_forgotten() {
    let dictionary = "为\twei\t90000\n侵权\tqin quan\t50000\n吗\tma\t90000\n嘛\tma\t20000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(AltModel))
        .with_learner(Box::new(WordLearner::default()));
    engine.set_input("weiqinquanma");
    let alt = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "为侵权嘛" && c.kind == CandidateKind::Sentence)
        .unwrap();
    assert!(alt.kind.forgettable());
    engine.commit(&alt);
    engine.set_input("weiqinquanma");
    assert_eq!(texts_of(&engine)[0], "为侵权嘛");

    assert!(!engine.forget(&alt).is_nothing());
    engine.set_input("weiqinquanma");
    assert_eq!(texts_of(&engine)[0], "为侵权吗");
}

/// 排在整句前面的是选过的词时，选排第一的整句仍是默认那条：转移按一次记，不进选择记录。
#[test]
fn picking_the_lead_sentence_below_a_chosen_word_is_not_an_explicit_pick() {
    struct SingleCharModel;
    impl sentence::LanguageModel for SingleCharModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            matches!(word, "一" | "接").then_some(-0.5)
        }
    }
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    let dictionary = "已接\tyi jie\t10\n一\tyi\t90000\n接\tjie\t90000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(SingleCharModel))
        .with_learner(Box::new(learner));
    for _ in 0..2 {
        engine.set_input("yijie");
        let word = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "已接" && c.kind == CandidateKind::Chinese)
            .unwrap();
        engine.commit(&word);
    }

    engine.set_input("yijie");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "已接");
    assert_eq!(items[1].text, "一接");
    assert_eq!(items[1].kind, CandidateKind::Sentence);
    engine.commit(&items[1]);
    assert_eq!(shared.lock().unwrap().1.pair(Some("一"), "接"), 1);

    engine.set_input("yijie");
    assert_eq!(texts_of(&engine)[0], "已接");
}

/// 删掉单字拼出来的短整句时，它内部学到的转移一起清掉，下次不再靠个人 n-gram 拼回来。
#[test]
fn forgetting_a_short_sentence_clears_its_internal_transitions() {
    struct CharModel;
    impl sentence::LanguageModel for CharModel {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "同") | (Some("同"), "以") => Some(-1.0),
                _ => None,
            }
        }
    }
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    let dictionary = "同\ttong\t90000\n以\tyi\t90000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(CharModel))
        .with_learner(Box::new(learner));
    let sentence = |engine: &mut Engine| {
        engine.set_input("tongyi");
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(items[0].text, "同以");
        assert_eq!(items[0].kind, CandidateKind::Sentence);
        items[0].clone()
    };
    let first = sentence(&mut engine);
    assert!(!engine.can_forget(&first));
    engine.commit(&first);
    assert!(shared.lock().unwrap().1.pair(Some("同"), "以") > 0);

    let again = sentence(&mut engine);
    assert!(engine.can_forget(&again));
    assert!(engine.forget(&again).learning);
    assert_eq!(shared.lock().unwrap().1.pair(Some("同"), "以"), 0);
}
