//! 上屏后的联想：先个人接续再语言模型、只给短的汉字词、上屏联想词推进上文。

use super::*;

use crate::traditional::TraditionalVariant;

/// 「开发」后面常接「者」「了」，还有一个标点与一个过长的片段，联想里都不该出现。
struct FollowModel;

impl LanguageModel for FollowModel {
    fn log_prob(&self, _previous: Option<&str>, _word: &str) -> Option<f64> {
        None
    }

    fn successors(&self, previous: &str, limit: usize) -> Vec<(String, f64)> {
        let words: &[&str] = match previous {
            "开发" => &["，", "了", "开发区管委会", "者"],
            "了" => &["吧"],
            "吗" => &["我", "你"],
            _ => &[],
        };
        // 越靠后概率越低
        (1..)
            .zip(words.iter().take(limit))
            .map(|(rank, word)| ((*word).to_owned(), -f64::from(rank)))
            .collect()
    }
}

fn follow_engine() -> Engine {
    engine()
        .with_language_model(Box::new(FollowModel))
        .with_learner(Box::new(WordLearner::default()))
}

fn commit_first(engine: &mut Engine, input: &str) -> String {
    engine.set_input(input);
    let first = engine.query().unwrap().candidates.items[0].clone();
    engine.commit(&first)
}

#[test]
fn follow_ups_list_short_han_words_after_a_committed_word() {
    let mut engine = follow_engine();
    assert!(engine.follow_ups(8).is_empty(), "句首没有上文");
    assert_eq!(commit_first(&mut engine, "kaifa"), "开发");
    assert_eq!(engine.follow_ups(8), ["了", "者"]);
    assert_eq!(engine.follow_ups(1), ["了"]);
    // 还在组句时不给
    engine.set_input("kai");
    assert!(engine.follow_ups(8).is_empty());
}

#[test]
fn the_users_own_continuations_come_first() {
    let mut engine = follow_engine();
    commit_first(&mut engine, "kaifa");
    commit_first(&mut engine, "kafei");
    commit_first(&mut engine, "kaifa");
    assert_eq!(engine.follow_ups(8), ["咖啡", "了", "者"]);
}

#[test]
fn a_rare_continuation_does_not_outrank_the_usual_one() {
    let mut engine = follow_engine();
    for _ in 0..5 {
        commit_first(&mut engine, "kaifa");
        engine.commit_follow_up("者");
        engine.break_chain();
    }
    commit_first(&mut engine, "kaifa");
    commit_first(&mut engine, "kafei");
    engine.break_chain();
    commit_first(&mut engine, "kaifa");
    let words = engine.follow_ups(8);
    assert_eq!(words[0], "者");
    assert!(words.contains(&"咖啡".to_owned()), "{words:?}");
}

#[test]
fn the_word_before_the_last_one_changes_the_order() {
    let mut engine = follow_engine();
    for (earlier, next) in [("kafei", "者"), ("kaifa", "了")] {
        for _ in 0..3 {
            commit_first(&mut engine, earlier);
            commit_first(&mut engine, "kaifa");
            engine.commit_follow_up(next);
            engine.break_chain();
        }
    }
    commit_first(&mut engine, "kafei");
    commit_first(&mut engine, "kaifa");
    assert_eq!(engine.follow_ups(1), ["者"]);
    engine.break_chain();
    commit_first(&mut engine, "kaifa");
    commit_first(&mut engine, "kaifa");
    assert_eq!(engine.follow_ups(1), ["了"]);
}

#[test]
fn committing_a_follow_up_moves_the_context_on() {
    let mut engine = follow_engine();
    commit_first(&mut engine, "kaifa");
    assert_eq!(engine.commit_follow_up("了"), "了");
    assert_eq!(engine.follow_ups(8), ["吧"]);
    // 联想词照常记转移：下次「开发」后面「了」排第一
    commit_first(&mut engine, "kaifa");
    assert_eq!(engine.follow_ups(8)[0], "了");
}

#[test]
fn follow_ups_follow_traditional_output() {
    let mut engine = follow_engine();
    engine.set_traditional(TraditionalVariant::Taiwan);
    assert_eq!(commit_first(&mut engine, "kaifa"), "開發");
    assert_eq!(engine.follow_ups(8), ["了", "者"]);
    assert_eq!(engine.commit_follow_up("了"), "了");
    assert_eq!(engine.follow_ups(8), ["吧"]);
}

#[test]
fn long_words_fall_back_to_their_tail() {
    let dict =
        Dictionary::parse("你好吗\tni hao ma\t10000\n软件开发\truan jian kai fa\t9000\n").unwrap();
    let mut engine = Engine::new(dict)
        .with_language_model(Box::new(FollowModel))
        .with_learner(Box::new(WordLearner::default()));
    assert_eq!(commit_first(&mut engine, "nihaoma"), "你好吗");
    assert_eq!(engine.follow_ups(8), ["我", "你"]);
    assert_eq!(commit_first(&mut engine, "ruanjiankaifa"), "软件开发");
    assert_eq!(engine.follow_ups(8), ["了", "者"]);
}

#[test]
fn question_mark_follows_only_question_particles() {
    let dict =
        Dictionary::parse("你好吗\tni hao ma\t10000\n什么\tshen me\t9000\n呢\tne\t8000\n").unwrap();
    let mut engine = Engine::new(dict).with_learner(Box::new(WordLearner::default()));
    assert_eq!(engine.follow_up_question_mark(), None, "句首没有上文");
    commit_first(&mut engine, "shenme");
    assert_eq!(engine.follow_up_question_mark(), None);
    commit_first(&mut engine, "ne");
    assert_eq!(engine.follow_up_question_mark(), Some("？"));
    commit_first(&mut engine, "nihaoma");
    assert_eq!(engine.follow_up_question_mark(), Some("？"));
    engine.set_full_width_punctuation(false);
    assert_eq!(engine.follow_up_question_mark(), Some("?"));
    // 问号上屏后上文断开，不再建议第二个
    engine.punctuate('?');
    assert_eq!(engine.follow_up_question_mark(), None);
}
