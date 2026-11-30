//! 上屏后的联想：先个人接续再语言模型、只给短的汉字词、上屏联想词推进上文。

use super::*;

use crate::traditional::TraditionalVariant;

#[test]
fn code_completions_return_complete_words_and_suffixes() {
    let table = qingjian_dictionary::CodeTable::parse(
        "中国\tkhlg\t100\n中国人\tklww\t30\n中国人民解放军\tklwp\t20\n人们\twwwu\t10\n",
    )
    .unwrap();
    let mut engine = follow_engine();
    engine.set_code_scheme(Some(crate::CodeScheme::new("wubi", table)));
    let candidates = engine.code_completions("中国", 9);
    assert_eq!(candidates.len(), 2);
    assert_eq!(
        (
            &*candidates[0].text,
            &*candidates[0].code,
            &*candidates[0].suffix
        ),
        ("中国人", "klww", "人")
    );
    assert_eq!(candidates[1].suffix, "人民解放军");
    assert_eq!(candidates[1].source, "中国人民解放军");
    assert_eq!(candidates[1].source_suffix, "人民解放军");
    assert_eq!(engine.code_completions("人", 9)[0].suffix, "们");
    assert!(engine.code_completions_after_commit("中国", 9).is_empty());
    engine.set_private(true);
    assert!(engine.code_completions("中国", 9).is_empty());
    engine.set_private(false);
    engine.set_input("a");
    assert!(engine.code_completions("中国", 9).is_empty());
}

#[test]
fn code_completions_keep_canonical_suffix_for_traditional_output() {
    let table = qingjian_dictionary::CodeTable::parse(
        "开发\tgant\t100\n开发区\tgnaq\t30\n开发者\tgnft\t20\n",
    )
    .unwrap();
    let mut engine = follow_engine();
    engine.set_code_scheme(Some(crate::CodeScheme::new("wubi", table)));
    engine.set_traditional(TraditionalVariant::Taiwan);
    let candidates = engine.code_completions("开发", 9);
    assert_eq!(candidates[0].text, "開發區");
    assert_eq!(candidates[0].suffix, "區");
    assert_eq!(candidates[0].source_suffix, "区");
}

#[test]
fn code_completions_after_commit_require_exact_committed_text() {
    let table =
        qingjian_dictionary::CodeTable::parse("开发\tgant\t100\n开发区\tgnaq\t30\n").unwrap();
    let mut engine = follow_engine();
    engine.set_code_scheme(Some(crate::CodeScheme::new("wubi", table)));
    assert_eq!(commit_first(&mut engine, "kaifa"), "开发");
    assert!(engine.code_completions_after_commit("开发", 9).is_empty());
    engine.set_phonetic(false);
    assert_eq!(commit_first(&mut engine, "gant"), "开发");
    assert_eq!(
        engine.code_completions_after_commit("开发", 9)[0].suffix,
        "区"
    );
    assert!(engine.code_completions_after_commit("开发。", 9).is_empty());
    assert!(engine.code_completions_after_commit("开发 ", 9).is_empty());
    engine.note_passthrough('!');
    assert!(engine.code_completions_after_commit("开发", 9).is_empty());
    assert_eq!(commit_first(&mut engine, "gant"), "开发");
    engine.break_chain();
    assert!(engine.code_completions_after_commit("开发", 9).is_empty());
}

#[test]
fn code_completions_skip_non_han_and_limit_after_filtering() {
    let table = qingjian_dictionary::CodeTable::parse(
        "中国A\tklaa\t100\n中国人\tklww\t10\n中国话\tklyt\t5\n",
    )
    .unwrap();
    let mut engine = follow_engine();
    engine.set_code_scheme(Some(crate::CodeScheme::new("wubi", table)));
    let candidates = engine.code_completions("中国", 1);
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].text, "中国人");
}

#[test]
fn code_completions_continue_from_the_original_suffix() {
    let table = qingjian_dictionary::CodeTable::parse(
        "中国\tkhlg\t100\n中国人\tklww\t30\n人们\twwwu\t10\n",
    )
    .unwrap();
    let mut engine = follow_engine();
    engine.set_code_scheme(Some(crate::CodeScheme::new("wubi", table)));
    engine.set_traditional(TraditionalVariant::Taiwan);

    let first = engine.code_completions("中国", 9);
    assert_eq!(first[0].text, "中國人");
    assert_eq!(first[0].suffix, "人");
    let next = engine.code_completions(&first[0].source_suffix, 9);
    assert_eq!(next[0].text, "人們");
    assert_eq!(next[0].suffix, "們");
}

#[test]
fn code_completions_merge_supplement_without_changing_normal_lookup() {
    let main = qingjian_dictionary::CodeTable::parse("中国\tkhlg\t50\n中国画\tklgl\t20\n").unwrap();
    let extra =
        qingjian_dictionary::CodeTable::parse("中国人\tklww\t1\n中国画\tklg\t100\n").unwrap();
    let mut scheme = crate::CodeScheme::new("wubi", main);
    scheme.association_extra = Some(extra);
    let mut engine = follow_engine();
    engine.set_code_scheme(Some(scheme));
    let completions = engine.code_completions("中国", 9);
    assert_eq!(
        completions
            .iter()
            .map(|item| item.text.as_str())
            .collect::<Vec<_>>(),
        ["中国画", "中国人"]
    );
    assert_eq!(completions[0].code, "klgl");
    assert!(
        engine
            .code_scheme()
            .unwrap()
            .table
            .lookup("klww", 9)
            .is_empty()
    );
}

/// 「开发」后面常接「者」「了」，还有一个标点与一个过长的片段，联想里都不该出现。
struct FollowModel;

impl LanguageModel for FollowModel {
    fn log_prob(&self, _previous: Option<&str>, _word: &str) -> Option<f64> {
        None
    }

    fn successors(&self, previous: &str, limit: usize) -> Vec<String> {
        let words: &[&str] = match previous {
            "开发" => &["，", "了", "开发区管委会", "者"],
            "了" => &["吧"],
            _ => &[],
        };
        words.iter().take(limit).map(|w| (*w).to_owned()).collect()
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
