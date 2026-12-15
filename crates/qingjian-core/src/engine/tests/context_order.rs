//! 没接选词模型时按上文给单字调序。

use super::*;

/// 「我」后面多接 把，「好」后面多接 吧。
struct BaModel;

impl sentence::LanguageModel for BaModel {
    fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
        match (previous, word) {
            (Some("我"), "把") | (Some("好"), "吧") => Some(-1.0),
            (Some("我"), "吧") | (Some("好"), "把") => Some(-9.0),
            (_, "我" | "好" | "把" | "吧") => Some(-4.0),
            _ => None,
        }
    }
}

fn ba_engine() -> Engine {
    let dictionary = "吧\tba\t90000\n把\tba\t60000\n我\two\t90000\n好\thao\t90000\n";
    Engine::new(Dictionary::parse(dictionary).unwrap()).with_language_model(Box::new(BaModel))
}

fn first_after(engine: &mut Engine, before: Option<&str>) -> String {
    engine.set_rescoring_context(before.map(str::to_owned));
    engine.set_input("ba");
    texts_of(engine)[0].clone()
}

#[test]
fn the_previous_word_decides_between_single_chars() {
    let mut engine = ba_engine();
    assert_eq!(first_after(&mut engine, None), "吧");
    assert_eq!(first_after(&mut engine, Some("我")), "把");
    assert_eq!(first_after(&mut engine, Some("好")), "吧");
}

/// 前面不是汉字（句首、标点后）时不按上文挪，仍按词频与选择次数排。
#[test]
fn no_han_before_the_cursor_keeps_the_order() {
    let mut engine = ba_engine();
    assert_eq!(first_after(&mut engine, Some("我。")), "吧");
    assert_eq!(first_after(&mut engine, Some("hello ")), "吧");
}

/// 长期选得多的是 吧，最近连选三次 把，把 就排到第一；选两次还不动。
#[test]
fn three_recent_picks_bring_a_char_to_the_front() {
    let mut engine = ba_engine().with_learner(Box::new(WordLearner::default()));
    for _ in 0..20 {
        engine.learner_mut().record_choice("ba", "ba", "吧");
    }
    let pick = |engine: &mut Engine| {
        engine.set_rescoring_context(Some("。".to_owned()));
        engine.set_input("ba");
        let item = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "把")
            .unwrap();
        engine.commit(&item);
    };
    pick(&mut engine);
    pick(&mut engine);
    assert_eq!(first_after(&mut engine, Some("。")), "吧");
    pick(&mut engine);
    assert_eq!(first_after(&mut engine, Some("。")), "把");
}

/// 高频双字词「好吧」在语料分词时合为一个词，拆开后的二元分 (好, 吧) 反而偏低；
/// 上文调序用 P(好吧) / P(好) 补回，全拼与九宫格在「好」后打 ba / 22 都把 吧 挪到第一。
#[test]
fn compound_word_unigram_recovers_context_order_for_full_and_nine_key() {
    struct CompoundModel;
    impl sentence::LanguageModel for CompoundModel {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "好") => Some(-5.5),
                (None, "好吧") => Some(-7.2),
                (None, "把") => Some(-5.0),
                (None, "吧") => Some(-6.0),
                (Some("好"), "把") => Some(-7.5),
                (Some("好"), "吧") => Some(-8.1),
                (Some("我"), "把") => Some(-2.0),
                (Some("我"), "吧") => Some(-9.0),
                (_, "我") => Some(-5.0),
                _ => None,
            }
        }
    }
    let dictionary = "把\tba\t90000\n吧\tba\t60000\n我\two\t90000\n好\thao\t90000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(CompoundModel));

    assert_eq!(first_after(&mut engine, None), "把");
    assert_eq!(first_after(&mut engine, Some("我")), "把");
    assert_eq!(first_after(&mut engine, Some("好")), "吧");

    engine.set_nine_key(true);
    engine.set_rescoring_context(Some("好".to_owned()));
    engine.set_input("22");
    assert_eq!(texts_of(&engine)[0], "吧");
    engine.set_rescoring_context(Some("我".to_owned()));
    engine.set_input("22");
    assert_eq!(texts_of(&engine)[0], "把");
}

/// 九宫格按解码音节记 `recent_picks`：连选三次非首选项后，下一次打数字键也能把它提到首位。
#[test]
fn nine_key_three_recent_picks_bring_a_char_to_the_front() {
    let mut engine = ba_engine().with_learner(Box::new(WordLearner::default()));
    engine.set_nine_key(true);
    for _ in 0..20 {
        engine.learner_mut().record_choice("ba", "ba", "吧");
    }
    let pick = |engine: &mut Engine| {
        engine.set_rescoring_context(Some("。".to_owned()));
        engine.set_input("22");
        let item = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "把")
            .unwrap();
        engine.commit(&item);
    };
    pick(&mut engine);
    pick(&mut engine);
    engine.set_rescoring_context(Some("。".to_owned()));
    engine.set_input("22");
    assert_eq!(texts_of(&engine)[0], "吧");
    pick(&mut engine);
    engine.set_rescoring_context(Some("。".to_owned()));
    engine.set_input("22");
    assert_eq!(texts_of(&engine)[0], "把");
}
