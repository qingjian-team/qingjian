//! 双拼万象式直接辅码：第 3 码直接 1 位辅码、4 码聚拢锁字、整句词图约束、精确消费、
//! preedit `[aux]` 分段、全拼回退与路径保护。

use qingjian_dictionary::AuxCodeTable;

use super::*;

const DIRECT_DICT: &str = "\
我\two\t50000\n\
们\tmen\t45000\n\
的\tde\t80000\n\
你\tni\t40000\n\
尼\tni\t8000\n\
拟\tni\t5000\n\
泥\tni\t2000\n\
霓\tni\t50\n\
好\thao\t35000\n\
号\thao\t20000\n\
豪\thao\t5000\n\
人\tren\t40000\n\
我们\two men\t60000\n\
你好\tni hao\t50000\n\
泥人\tni ren\t1500\n\
霓虹\tni hong\t900\n\
虹\thong\t2000\n\
窝\two\t500\n\
卖\tmai\t3000\n\
";

fn direct_aux_table() -> Arc<dyn AuxCodeLookup> {
    Arc::new(
        AuxCodeTable::from_pairs([
            ("我".to_owned(), "pm".to_owned()),
            ("们".to_owned(), "rm".to_owned()),
            ("的".to_owned(), "bs".to_owned()),
            ("你".to_owned(), "rx".to_owned()),
            ("尼".to_owned(), "sb".to_owned()),
            ("拟".to_owned(), "sy".to_owned()),
            ("泥".to_owned(), "sn".to_owned()),
            ("霓".to_owned(), "ye".to_owned()),
            ("好".to_owned(), "nz".to_owned()),
            ("号".to_owned(), "kk".to_owned()),
            ("豪".to_owned(), "ws".to_owned()),
            ("人".to_owned(), "pn".to_owned()),
            ("虹".to_owned(), "cg".to_owned()),
            ("窝".to_owned(), "mn".to_owned()),
            ("卖".to_owned(), "et".to_owned()),
        ])
        .unwrap(),
    )
}

struct DirectModel;

impl LanguageModel for DirectModel {
    fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
        match (previous, word) {
            (_, "我们") => Some(-4.0),
            (Some("我们"), "的") => Some(-2.5),
            (Some("我们"), "你好") => Some(-4.5),
            (Some("我们"), "霓虹") => Some(-5.0),
            (_, "你好") => Some(-4.0),
            (_, "霓虹") => Some(-6.0),
            (_, "的") => Some(-3.0),
            (_, "你") => Some(-4.5),
            (_, "好") => Some(-4.8),
            (_, "泥") => Some(-7.5),
            (_, "霓") => Some(-9.5),
            (_, "窝") => Some(-8.0),
            (_, "卖") => Some(-8.0),
            _ => None,
        }
    }
}

fn direct_engine() -> Engine {
    let mut engine = Engine::new(Dictionary::parse(DIRECT_DICT).unwrap())
        .with_language_model(Box::new(DirectModel))
        .with_aux_codes(vec![direct_aux_table()]);
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_aux_enabled(true);
    engine.set_aux_mode(AuxCodeMode::Direct);
    engine
}

#[test]
fn third_key_filters_single_char_and_consumes_all_three_keys() {
    let learner = CountingLearner(HashMap::new());
    let mut engine = direct_engine().with_learner(Box::new(learner));
    // `niy` = 小鹤双拼 `ni` + 1 位辅码 `y`（霓 = ye，虽然词频最低 50，仍直出首位）
    engine.set_input("niy");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "霓");
    assert_eq!(query.marked_text(), "ni[y]");
    assert_eq!(
        query
            .marked_segments()
            .iter()
            .map(|s| (s.text.as_str(), s.kind))
            .collect::<Vec<_>>(),
        [("ni", MarkedKind::Typed), ("[y]", MarkedKind::AuxCode)]
    );

    let first = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&first), "霓");
    assert!(engine.composition().is_empty());
    // 学习键记的是解码后的纯全拼 `ni`，不是 `niy`
    assert_eq!(engine.recent_commits.last().unwrap().input, "ni");
}

#[test]
fn gather_key_locks_four_keys_into_two_plus_two_single_char() {
    let mut engine = direct_engine();
    // `nisn`（4 键）未按聚拢键前按两音节解析；按 `/` 后锁定为 `ni[sn]` → 「泥」（区分同首码 `s` 的 尼/拟/泥）
    engine.set_input("nisn");
    assert!(engine.takes_aux_gather('/'));
    engine.push('/');
    assert!(!engine.raw_mode());

    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items.len(), 1);
    assert_eq!(query.candidates.items[0].text, "泥");
    assert_eq!(query.marked_text(), "ni[sn]");

    let cand = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&cand), "泥");
    assert!(engine.composition().is_empty());
}

#[test]
fn gather_key_ignores_short_paths_like_src_and_a_slash_b() {
    let mut engine = direct_engine();
    for short in ["a", "sr", "src", "dev"] {
        engine.set_input(short);
        assert!(
            !engine.takes_aux_gather('/'),
            "{short}/ should not trigger gather lock"
        );
        engine.push('/');
        assert!(engine.raw_mode(), "{short}/ should enter raw mode");
    }
}

#[test]
fn mid_sentence_direct_aux_one_char_and_both_chars() {
    let mut engine = direct_engine();
    // 5 键 `nirhc` = `ni[r]` + `hao` → 「你好」
    engine.set_input("nirhc");
    let q5 = engine.query().unwrap();
    assert_eq!(q5.candidates.items[0].text, "你好");
    assert_eq!(q5.marked_text(), "ni[r]'hao");

    // 6 键 `nirhcn` = `ni[r]` + `hao[n]` → 「你好」
    engine.set_input("nirhcn");
    let q6 = engine.query().unwrap();
    assert_eq!(q6.candidates.items[0].text, "你好");
    assert_eq!(q6.marked_text(), "ni[r]'hao[n]");

    // 9 键整句 `womfnirhc` = `wo'men'ni[r]'hao` → 「我们你好」
    engine.set_input("womfnirhc");
    let q9 = engine.query().unwrap();
    assert_eq!(q9.candidates.items[0].text, "我们你好");
    assert_eq!(q9.marked_text(), "wo'men'ni[r]'hao");
}

#[test]
fn mid_sentence_locked_gather_and_partial_commit() {
    let mut engine = direct_engine();
    // 关闭暂留以便直接观察每步 drain_prefix
    engine.set_hold_selections(false);
    // `womf`（我们）+ `niye/`（霓[ye] 锁字）+ `hs`（小鹤 hong = hs → 虹）= 「我们霓虹」
    engine.set_input("womfniye/hs");
    assert!(!engine.raw_mode());
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "我们霓虹");
    assert_eq!(query.marked_text(), "wo'men'ni[ye]'hong");

    // 分步选前缀「我们」：只消耗 `womf`（4 字节），剩余 `niye/hs` 保持锁字完整
    let prefix = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "我们")
        .cloned()
        .expect("prefix 我们 should be offered");
    assert_eq!(engine.commit(&prefix), "我们");
    assert_eq!(engine.composition().text(), "niye/hs");

    let q_rest = engine.query().unwrap();
    assert_eq!(q_rest.candidates.items[0].text, "霓虹");
    // 再分步选「霓」：精确消耗 `niye/`（5 字节），留下 `hs`
    let ni = q_rest
        .candidates
        .items
        .iter()
        .find(|c| c.text == "霓")
        .cloned()
        .expect("prefix 霓 should be offered");
    assert_eq!(engine.commit(&ni), "霓");
    assert_eq!(engine.composition().text(), "hs");
}

#[test]
fn normal_two_and_three_char_shuangpin_not_hijacked_by_direct_aux() {
    let mut engine = direct_engine();
    // 4 键 `nihc` → 「你好」，不误拆成 `ni[h] + c…`
    engine.set_input("nihc");
    let q4 = engine.query().unwrap();
    assert_eq!(q4.candidates.items[0].text, "你好");
    assert_eq!(q4.marked_text(), "ni'hao");

    // 6 键 `womfde` = `wo'men'de` → 「我们的」，不被偶然的 `3+3`（`wo[m]` + `fd[e]`）抢走
    engine.set_input("womfde");
    let q6 = engine.query().unwrap();
    assert_eq!(q6.candidates.items[0].text, "我们的");
    assert_eq!(q6.marked_text(), "wo'men'de");
}

#[test]
fn toned_window_and_raw_display_work_with_direct_aux() {
    let mut engine = direct_engine();
    engine.set_show_tones(true);
    engine.set_input("nirhc");
    let query = engine.query().unwrap();
    let toned = vec!["nǐ".to_owned(), "hǎo".to_owned()];
    let (segments, _) = query.window_segments(Some(&toned));
    assert_eq!(
        segments
            .iter()
            .map(|s| (s.text.as_str(), s.kind))
            .collect::<Vec<_>>(),
        [
            ("nǐ", MarkedKind::Typed),
            ("[r]", MarkedKind::AuxCode),
            ("'hǎo", MarkedKind::Typed),
        ]
    );

    engine.set_shuangpin_raw_preedit(true);
    engine.set_shuangpin_raw_window(true);
    let raw_query = engine.query().unwrap();
    assert_eq!(raw_query.marked_text(), "nirhc");
    let (raw_segs, _) = raw_query.window_segments(Some(&toned));
    assert_eq!(raw_segs[0].text, "nirhc");
}

#[test]
fn direct_mode_disables_trigger_in_shuangpin_and_falls_back_in_full_pinyin() {
    let mut engine = direct_engine();
    engine.set_input("nihc");
    assert!(engine.direct_aux_active());
    assert!(!engine.aux_trigger(';'));

    // 切到全拼：直接辅码自动回退为引导键模式
    engine.set_shuangpin(None);
    engine.set_input("nihao");
    assert!(!engine.direct_aux_active());
    assert!(engine.aux_trigger(';'));
}

#[test]
fn locked_miss_shows_empty_by_default_and_falls_back_when_weighting() {
    let mut engine = direct_engine();
    engine.set_input("nizq/");
    let query = engine.query().unwrap();
    assert!(query.candidates.items.is_empty());
    assert_eq!(query.marked_text(), "ni[zq]");

    // 退格删掉 `/` 后立即恢复解锁态
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "nizq");

    // 开启加权模式后，锁码无命中回退到原音节候选
    engine.set_aux_weighting(true);
    engine.set_input("nizq/");
    let weighted = engine.query().unwrap();
    assert!(!weighted.candidates.items.is_empty());
}

#[test]
fn direct_aux_sentence_commit_records_user_ngram_transitions() {
    let learner = WordLearner::default();
    let shared = Arc::clone(&learner.shared);
    let mut engine = direct_engine().with_learner(Box::new(learner));
    engine.set_input("womfnirhc");
    let query = engine.query().unwrap();
    let sentence = query.candidates.items[0].clone();
    assert_eq!(sentence.text, "我们你好");
    assert_eq!(sentence.kind, CandidateKind::Sentence);

    engine.commit(&sentence);
    let (_, ngram) = &*shared.lock().unwrap();
    assert!(ngram.count("我们") > 0);
    assert!(ngram.count("你好") > 0);
}
