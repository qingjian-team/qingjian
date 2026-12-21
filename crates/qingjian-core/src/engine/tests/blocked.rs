//! 屏蔽词：候选里含有屏蔽词的整条都不出。

use super::*;

fn engine_with(words: &str) -> Engine {
    Engine::new(Dictionary::parse(words).unwrap())
}

#[test]
fn blocked_words_hide_the_candidate_that_contains_them() {
    let mut engine = engine_with("搜狗\tsou gou\t9000\n搜\t sou\t50\n开发\tkai fa\t9000\n");
    engine.set_input("sougou");
    assert!(texts_of(&engine).iter().any(|text| text == "搜狗"));

    engine.set_blocked_words(vec!["搜狗".to_owned()]);
    engine.set_input("sougou");
    assert!(!texts_of(&engine).iter().any(|text| text.contains("搜狗")));
    // 别的词不受影响
    engine.set_input("kaifa");
    assert_eq!(texts_of(&engine).first().map(String::as_str), Some("开发"));
}

/// 屏蔽词按「含有」算：挡掉 `搜狗` 也挡掉 `搜狗拼音`、`搜狗输入法`。
#[test]
fn blocked_words_also_hide_longer_words_containing_them() {
    let mut engine = engine_with(
        "搜狗\tsou gou\t9000\n搜狗拼音\tsou gou pin yin\t8000\n搜狗输入法\tsou gou shu ru fa\t7000\n",
    );
    engine.set_blocked_words(vec!["搜狗".to_owned()]);
    engine.set_input("sougou");
    let texts = texts_of(&engine);
    assert!(!texts.iter().any(|text| text.contains("搜狗")));
}

/// 自定义短语是用户自己写下的原文，屏蔽词不管它。
#[test]
fn blocked_words_leave_custom_phrases_alone() {
    let phrase = crate::CustomPhrase {
        code: "sg".to_owned(),
        text: "搜狗".to_owned(),
        weight: 1,
        enabled: true,
    };
    let mut engine = engine_with("搜狗\tsou gou\t9000\n");
    engine.set_custom_phrases(vec![phrase]).unwrap();
    engine.set_blocked_words(vec!["搜狗".to_owned()]);
    engine.set_input("sg");
    assert!(texts_of(&engine).iter().any(|text| text == "搜狗"));
}

/// 空串不参与匹配：`""` 会被 `contains` 当成命中一切。
#[test]
fn empty_blocked_word_is_ignored() {
    let mut engine = engine_with("开发\tkai fa\t9000\n");
    engine.set_blocked_words(vec![String::new()]);
    engine.set_input("kaifa");
    assert_eq!(texts_of(&engine).first().map(String::as_str), Some("开发"));
}

#[derive(Default)]
struct CloudBlockLearner {
    blocked: std::collections::HashSet<String>,
}

impl Learner for CloudBlockLearner {
    fn record(&mut self, _candidate: &Candidate) {}
    fn weight(&self, _text: &str) -> u32 {
        0
    }
    fn has_weights(&self) -> bool {
        false
    }
    fn has_choices_for(&self, _input: &str) -> bool {
        false
    }
    fn block_cloud(&mut self, text: &str) -> bool {
        self.blocked.insert(text.to_owned())
    }
    fn is_cloud_blocked(&self, text: &str) -> bool {
        self.blocked.contains(text)
    }
}

/// 屏蔽词与云联想删除表都过滤云端返回（词 + 整句，issue #1331）。
#[test]
fn blocked_and_forgotten_cloud_candidates_are_filtered_from_predictions() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = Engine::new(Dictionary::parse("天气\ttian qi\t9000\n").unwrap())
        .with_learner(Box::new(CloudBlockLearner::default()))
        .with_predictor(Box::new(EchoPredictor {
            submitted: std::rc::Rc::clone(&submitted),
            replies: vec![
                Prediction {
                    sequence: 2,
                    words: vec![
                        cloud("天琦", &["tian", "qi"]),
                        cloud("天齐", &["tian", "qi"]),
                    ],
                    sentence: Some("今天广告词".to_owned()),
                },
                Prediction {
                    sequence: 1,
                    words: vec![
                        cloud("天琦", &["tian", "qi"]),
                        cloud("天齐", &["tian", "qi"]),
                    ],
                    sentence: Some("今天天气不错".to_owned()),
                },
            ],
            sentence: true,
        }));
    engine.set_blocked_words(vec!["广告".to_owned()]);

    engine.set_input("tianqi");
    engine.request_prediction(None, &[]);
    let first = engine.poll_prediction().expect("first prediction");
    assert_eq!(
        first
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>(),
        vec!["天琦", "天齐"]
    );
    assert_eq!(first.sentence.as_deref(), Some("今天天气不错"));

    // 删除云词「天琦」后应返回云删除结果并写入云屏蔽表
    let forgotten = engine.forget(&cloud("天琦", &["tian", "qi"]).into_candidate());
    assert!(forgotten.cloud_blocked);
    assert!(!forgotten.is_nothing());

    // 下一轮云联想返回同词「天琦」和含屏蔽词「广告」的整句，两者都应被过滤
    engine.request_prediction(None, &[]);
    let second = engine.poll_prediction().expect("second prediction");
    assert_eq!(
        second
            .words
            .iter()
            .map(|w| w.text.as_str())
            .collect::<Vec<_>>(),
        vec!["天齐"]
    );
    assert_eq!(second.sentence, None);
}
