//! 上屏后联想里的问号：什么时候给、点了怎么上屏。

use qingjian_core::Engine;
use qingjian_dictionary::Dictionary;
use qingjian_learning::FrequencyLearner;

use crate::{KeyAction, MobileKeyboard, ShellCommand, SurfaceMetrics};

use super::{find_key_center, tap_at};

fn type_and_pick(kb: &mut MobileKeyboard, pinyin: &str) {
    for ch in pinyin.chars() {
        let (x, y) = find_key_center(
            kb,
            |a| matches!(a, KeyAction::Letter { ch: c, .. } if *c == ch),
        );
        let _ = tap_at(kb, 1, x, y, 100);
    }
    let _ = kb.session_mut().select_candidate(0);
}

fn first_word(kb: &MobileKeyboard) -> Option<&str> {
    kb.session().candidates().first().map(|c| c.word.as_str())
}

#[test]
fn question_mark_leads_after_a_question_and_commits_as_punctuation() {
    let dict = Dictionary::parse("你好吗\tni hao ma\t12000\n开发\tkai fa\t10000\n")
        .expect("valid dictionary");
    let engine = Engine::new(dict).with_learner(Box::new(FrequencyLearner::default()));
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("mobile keyboard init");

    type_and_pick(&mut kb, "nihaoma");
    assert_eq!(first_word(&kb), Some("？"));
    assert_eq!(
        kb.session_mut().select_candidate(0),
        vec![ShellCommand::CommitText("？".to_owned())]
    );
    assert!(kb.session().candidates().is_empty(), "问号后面不再联想");

    type_and_pick(&mut kb, "kaifa");
    assert_eq!(first_word(&kb), None, "没有语气词的词后面不给标点");
}

#[test]
fn question_mark_stays_out_of_half_width_fields() {
    let dict = Dictionary::parse("你好吗\tni hao ma\t12000\n").expect("valid dictionary");
    let engine = Engine::new(dict).with_learner(Box::new(FrequencyLearner::default()));
    let mut kb = MobileKeyboard::from_engine(engine, SurfaceMetrics::default(), false)
        .expect("mobile keyboard init");
    kb.set_input_context(false, true, false, false);
    type_and_pick(&mut kb, "nihaoma");
    assert_eq!(first_word(&kb), None);
}
