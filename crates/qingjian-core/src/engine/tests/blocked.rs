//! 屏蔽词：候选里含有屏蔽词的整条都不出。

use super::*;
use crate::BlockedWord;

fn engine_with(words: &str) -> Engine {
    Engine::new(Dictionary::parse(words).unwrap())
}

#[test]
fn blocked_words_hide_the_candidate_that_contains_them() {
    let mut engine = engine_with("搜狗\tsou gou\t9000\n搜\t sou\t50\n开发\tkai fa\t9000\n");
    engine.set_input("sougou");
    assert!(texts_of(&engine).iter().any(|text| text == "搜狗"));

    engine.set_blocked_words(vec![BlockedWord::containing("搜狗").unwrap()]);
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
    engine.set_blocked_words(vec![BlockedWord::containing("搜狗").unwrap()]);
    engine.set_input("sougou");
    let texts = texts_of(&engine);
    assert!(!texts.iter().any(|text| text.contains("搜狗")));
}

/// 自定义短语是用户自己写下的原文，屏蔽词不管它。
#[test]
fn blocked_words_leave_custom_phrases_alone() {
    let phrase = crate::CustomPhrase {
        weight: 1,
        ..crate::CustomPhrase::new("sg", "搜狗")
    };
    let mut engine = engine_with("搜狗\tsou gou\t9000\n");
    engine.set_custom_phrases(vec![phrase]).unwrap();
    engine.set_blocked_words(vec![BlockedWord::containing("搜狗").unwrap()]);
    engine.set_input("sg");
    assert!(texts_of(&engine).iter().any(|text| text == "搜狗"));
}

/// 只挡这个词的条目：含有它的长词照出。
#[test]
fn exact_blocked_words_leave_longer_words_alone() {
    let mut engine = engine_with("你哪\tni na\t9000\n你哪里\tni na li\t8000\n你\tni\t50\n");
    engine.set_blocked_words(vec![BlockedWord::exact("你哪").unwrap()]);
    engine.set_input("nina");
    let texts = texts_of(&engine);
    assert!(!texts.iter().any(|text| text == "你哪"), "{texts:?}");
    assert!(texts.iter().any(|text| text == "你哪里"), "{texts:?}");
}

/// #1393：随包英文词没有学习记录，删不掉，但能屏蔽；大小写随便打都不再出。
#[test]
fn bundled_english_words_cannot_be_forgotten_but_can_be_blocked() {
    let words = WordList::parse("Nina\tnina\t5000\n").unwrap();
    let mut engine = engine_with("你\tni\t50\n那\tna\t50\n").with_english(words);
    engine.set_input("nina");
    let nina = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.kind == CandidateKind::English)
        .expect("英文候选");
    assert!(!engine.can_forget(&nina));
    let word = engine.block_target(&nina).expect("能屏蔽");
    assert_eq!(word, BlockedWord::exact("Nina").unwrap());
    engine.set_blocked_words(vec![word]);
    for typed in ["nina", "Nina"] {
        engine.set_input(typed);
        assert!(
            !texts_of(&engine)
                .iter()
                .any(|text| text.eq_ignore_ascii_case("nina")),
            "{typed}"
        );
    }
}

/// 英文模式下空格上屏首选：敲出来的词屏蔽了也留着、照敲的样子给，纠错出来的别的词不会顶上来；
/// 屏蔽的词作为别的输入的补全、纠错时照样不出。
#[test]
fn english_mode_keeps_the_typed_word_even_when_blocked() {
    let words = WordList::parse("Nina\tnina\t5000\nninja\tninja\t9000\n").unwrap();
    let mut engine = engine_with("你\tni\t50\n").with_english(words);
    engine.set_blocked_words(vec![BlockedWord::exact("Nina").unwrap()]);
    engine.set_english_mode(true);
    engine.set_input("nina");
    assert_eq!(texts_of(&engine)[0], "nina");
    engine.set_input("nin");
    let texts = texts_of(&engine);
    assert!(texts.iter().any(|text| text == "ninja"), "{texts:?}");
    assert!(
        !texts.iter().any(|text| text.eq_ignore_ascii_case("nina")),
        "{texts:?}"
    );
}

/// 屏蔽一个词，它带出来的 emoji 一起不出；别的词带的照出。
#[test]
fn emoji_of_a_blocked_word_are_hidden_with_it() {
    let table = EmojiTable::parse("广播\t📻\n广博\t📚\n").unwrap();
    let mut engine = engine_with("广播\tguang bo\t9000\n广博\tguang bo\t800\n").with_emoji(table);
    engine.set_blocked_words(vec![BlockedWord::exact("广播").unwrap()]);
    engine.set_input("guangbo");
    let texts = texts_of(&engine);
    assert_eq!(texts[0], "广博");
    assert!(texts.iter().any(|text| text == "📚"), "{texts:?}");
    assert!(!texts.iter().any(|text| text == "📻"), "{texts:?}");
}

/// 屏蔽词按简体比：繁体输出开着时屏蔽的那个词，存的是简体、下次不再出。
#[test]
fn blocking_under_traditional_output_stores_the_simplified_word() {
    let mut engine = engine_with("开发\tkai fa\t9000\n");
    engine.set_traditional(crate::TraditionalVariant::Taiwan);
    engine.set_input("kaifa");
    let shown = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(shown.text, "開發");
    let word = engine.block_target(&shown).expect("能屏蔽");
    assert_eq!(word, BlockedWord::exact("开发").unwrap());
    engine.set_blocked_words(vec![word]);
    engine.set_input("kaifa");
    assert!(!texts_of(&engine).iter().any(|text| text == "開發"));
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
    engine.set_blocked_words(vec![BlockedWord::containing("广告").unwrap()]);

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
