//! 上屏后的联想（#861）：选词后候选条接着给联想词，点了上屏并接着联想；光标前不再是刚上屏的词、或开关关着就不给。
use std::path::Path;

use qingjian_android::{Frame, InputOptions, Session};
use qingjian_core::Engine;
use qingjian_core::sentence::LanguageModel;
use qingjian_dictionary::Dictionary;

/// 「我们」后面接「一起」「去」，「一起」后面接「去」。
struct FollowModel;

impl LanguageModel for FollowModel {
    fn log_prob(&self, _previous: Option<&str>, _word: &str) -> Option<f64> {
        None
    }

    fn successors(&self, previous: &str, limit: usize) -> Vec<(String, f64)> {
        let words: &[&str] = match previous {
            "我们" => &["一起", "去"],
            "一起" => &["去"],
            _ => &[],
        };
        (1..)
            .zip(words.iter().take(limit))
            .map(|(rank, word)| ((*word).to_owned(), -f64::from(rank)))
            .collect()
    }
}

fn session() -> Session {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/sample");
    let engine = Engine::new(Dictionary::from_path(sample.join("dict.tsv")).unwrap())
        .with_language_model(Box::new(FollowModel));
    let code_table =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets/sample/wubi86.tsv");
    let user_dir = std::env::temp_dir().join(format!("qingjian-follow-{}", std::process::id()));
    Session::new(engine, code_table, sample, user_dir)
}

fn texts(frame: &Frame) -> Vec<&str> {
    frame.candidates.iter().map(|c| c.text.as_str()).collect()
}

/// 打 women 选上 我们，返回上屏那一帧。
fn commit_women(session: &mut Session) -> Frame {
    let mut frame = None;
    for c in "women".chars() {
        frame = Some(session.push(c));
    }
    let index = texts(frame.as_ref().unwrap())
        .iter()
        .position(|text| *text == "我们")
        .unwrap();
    let frame = session.select(index);
    assert_eq!(frame.commit, "我们");
    frame
}

#[test]
fn a_committed_word_offers_follow_ups_that_chain() {
    let mut session = session();
    let frame = commit_women(&mut session);
    assert_eq!(texts(&frame), ["一起", "去"]);
    // 光标停下后壳问补全：刚上屏的词还在光标前就留着
    let frame = session.complete("我们");
    assert_eq!(texts(&frame), ["一起", "去"]);
    let frame = session.select(0);
    assert_eq!(frame.commit, "一起");
    assert_eq!(texts(&frame), ["去"]);
    let frame = session.select(0);
    assert_eq!(frame.commit, "去");
    assert!(frame.candidates.is_empty());
}

#[test]
fn follow_ups_go_away_when_the_word_is_no_longer_before_the_cursor() {
    let mut session = session();
    commit_women(&mut session);
    assert!(session.complete("我").candidates.is_empty());
    // 不再接着给：下一次问补全也是空的
    assert!(session.complete("我们").candidates.is_empty());
}

#[test]
fn typing_replaces_follow_ups_and_clear_dismisses_the_offer() {
    let mut session = session();
    commit_women(&mut session);
    assert!(session.has_offer(), "删除键与重输先收起联想推荐，不删字");
    let dismissed = session.clear();
    assert!(dismissed.commit.is_empty());
    assert!(dismissed.candidates.is_empty());
    assert!(!session.has_offer());

    commit_women(&mut session);
    let frame = session.push('n');
    assert!(!texts(&frame).contains(&"一起"));
    assert!(!session.has_offer());
}

#[test]
fn the_setting_turns_follow_ups_off() {
    let mut session = session();
    let options: InputOptions = serde_json::from_str(
        r#"{"full_width_punctuation":true,"english_in_chinese":true,"chinese_first":false,"follow_ups":false}"#,
    )
    .unwrap();
    session.set_options(&options);
    assert!(commit_women(&mut session).candidates.is_empty());
}
