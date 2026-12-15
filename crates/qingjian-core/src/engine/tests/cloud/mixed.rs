//! 云端混合词的文字对齐、候选上屏和用户词学习边界。

use crate::Prediction;
use crate::engine::tests::{EchoPredictor, WordLearner, cloud, engine};

#[test]
fn mixed_words_preserve_text_and_require_complete_english_tokens() {
    let syllables = ["hui", "xiao", "hao", "duo", "shao", "token"];
    let joined = cloud("会消耗多少token", &syllables);
    let spaced = cloud("会消耗多少 token", &syllables);
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted: Default::default(),
        sentence: false,
        replies: vec![Prediction {
            sequence: 1,
            words: vec![
                joined.clone(),
                spaced.clone(),
                cloud("会消耗多少money", &syllables),
                cloud(
                    "会消耗多少money",
                    &["hui", "xiao", "hao", "duo", "shao", "money"],
                ),
            ],
            sentence: None,
        }],
    }));
    engine.set_input("huixiaohaoduoshaotoken");
    engine.request_prediction(None, &[]).unwrap();
    assert_eq!(engine.poll_prediction().unwrap().words, [joined, spaced]);
    for (typed, text, reading, accepted) in [
        ("woyongapi", "我用API", "wo yong api", true),
        ("apihenyouyong", "API很有用", "API hen you yong", true),
        ("yongapicha", "用API查", "yong API cha", true),
        ("woyonga", "我用API", "wo yong api", false),
        ("woyongabi", "我用API", "wo yong api", false),
        ("xframework", "我用Framework", "wo yong framework", false),
        ("xframework", "我Framework", "wo framework", false),
        ("api", "API", "api", false),
        ("woyongapi", "我用A-PI", "wo yong api", false),
        ("woyongapi", "我用，API", "wo yong a api", false),
        ("woyongapi", "我用API", "wo yong a pi", false),
        ("wode", "我的", "wo token", false),
    ] {
        engine.set_input(typed);
        let mut words = vec![cloud(text, &reading.split_whitespace().collect::<Vec<_>>())];
        engine.validate_cloud_words(&mut words);
        assert_eq!(!words.is_empty(), accepted, "{typed} {text}");
    }
}

#[test]
fn mixed_cloud_commit_consumes_input_without_learning_a_pinyin_word() {
    let mut engine = engine().with_learner(Box::new(WordLearner::default()));
    for (typed, text, syllables) in [
        ("woyongapi", "我用API", vec!["wo", "yong", "api"]),
        ("wodea", "我的A", vec!["wo", "de", "a"]),
    ] {
        engine.set_input(typed);
        let candidate = cloud(text, &syllables).into_candidate();
        assert_eq!(engine.commit(&candidate), text);
        assert!(engine.composition().is_empty());
        assert!(engine.learner().user_words().is_none());
        assert!(engine.chain.previous_syllables().is_empty());
        assert_eq!(engine.learner().choice_weight(typed, text), 1);
    }
}
