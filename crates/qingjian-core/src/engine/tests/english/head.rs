//! 句首英文的中英混输：`firefoxliulanqi` → Firefox浏览器，全拼与双拼。

use super::*;

#[test]
fn english_head_plus_pinyin_tail_works_for_full_and_shuangpin() {
    let make_engine = || {
        let dictionary = Dictionary::parse(
            "浏览器\tliu lan qi\t900000\n账号\tzhang hao\t900000\n爱人\tai ren\t900000\n爱\tai\t50000\n人\tren\t50000\n长句\tchang ju\t90000\n",
        )
        .unwrap();
        let english = WordList::parse(
            "Firefox\tfirefox\t4500\nGitHub\tgithub\t4800\nAI\tai\t5000\nChang\tchang\t3000\n",
        )
        .unwrap();
        Engine::new(dictionary).with_english(english)
    };

    // 全拼：`firefoxliulanqi` → 首位 Firefox浏览器，选 Firefox 则只消费英文头留 `liulanqi`
    let mut full = make_engine();
    full.set_input("firefoxliulanqi");
    let query = full.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "Firefox浏览器");
    assert_eq!(query.marked_text(), "firefox'liu'lan'qi");
    let mixed = query.candidates.items[0].clone();
    assert_eq!(full.commit(&mixed), "Firefox浏览器");
    assert!(full.composition().is_empty());

    full.set_input("firefoxliulanqi");
    let query = full.query().unwrap();
    let head_only = query
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "Firefox")
        .expect("附带英文头本身");
    assert_eq!(full.commit(&head_only), "");
    assert_eq!(full.composition().text(), "liulanqi");
    let tail_query = full.query().unwrap();
    assert_eq!(tail_query.held, "Firefox");
    assert_eq!(tail_query.candidates.items[0].text, "浏览器");
    let browser = tail_query.candidates.items[0].clone();
    assert_eq!(full.commit(&browser), "Firefox浏览器");
    assert!(full.composition().is_empty());

    // 2 字母合法拼音头（`ai`）不误拆 `airen` 成 `AI人`
    full.set_input("airen");
    assert_eq!(texts_of(&full)[0], "爱人");

    // 开头本身能读成拼音的英文词不切：`changju` 是在打 长句，不是 Chang据
    assert!(full.split_english_head("changju").is_none());
    full.set_input("changju");
    assert_eq!(texts_of(&full)[0], "长句");

    // 双拼（小鹤）：`githubvhhc`（github + zhang'hao）→ GitHub账号，上屏吃净
    let mut sp = make_engine();
    sp.set_shuangpin(Some(Scheme::Xiaohe));
    sp.set_input("githubvhhc");
    let query = sp.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "GitHub账号");
    assert_eq!(query.marked_text(), "github'zhang'hao");
    let top = query.candidates.items[0].clone();
    assert_eq!(sp.commit(&top), "GitHub账号");
    assert!(sp.composition().is_empty());
}

/// 句首英文混输对称保护：
/// 1. 高频个人词「我在」不会把完整尾段 `woai` 静默纠成 `GitHub我在`；
/// 2. 4+ 字母英文头（`rustkaifa`）胜过靠简拼硬凑的 `如上图开发`。
#[test]
fn mixed_head_keeps_credible_typed_tail_and_beats_abbreviated_plain() {
    struct Model;

    impl LanguageModel for Model {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            match word {
                "我爱" => Some(-10.1),
                "我在" => Some(-6.5),
                "开发" => Some(-8.5),
                "如上图" => Some(-13.5),
                _ => None,
            }
        }
    }

    const DICT: &str = "我\two\t900000\n爱\tai\t50000\n在\tzai\t500000\n我爱\two ai\t50000\n我在\two zai\t500000\n\
        开发\tkai fa\t200000\n如上图\tru shang tu\t80000\n如\tru\t20000\n上\tshang\t20000\n图\ttu\t20000\n";
    let words = WordList::parse("GitHub\tgithub\t4800\nrust\trust\t3740\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_language_model(Box::new(Model))
        .with_english(words)
        .with_learner(Box::new(WordLearner::default()));

    for _ in 0..20 {
        engine.set_input("wozai");
        let wozai = engine.query().unwrap().candidates.items[0].clone();
        assert_eq!(wozai.text, "我在");
        engine.commit(&wozai);
    }

    engine.set_input("githubwoai");
    assert_eq!(texts_of(&engine)[0], "GitHub我爱");

    engine.set_input("rustkaifa");
    let items = texts_of(&engine);
    assert_eq!(items[0], "rust开发");
    assert_eq!(items[1], "如上图开发");
}

/// 简拼下教过中文就按中文读：`sm` 作为英文词认得，也不能把选过的 什么的 顶成 `SM的`；
/// 选错了删掉改打英文头，混输恢复。
#[test]
fn chosen_abbreviation_overrides_the_english_head() {
    const DICT: &str = "什么的\tshen me de\t100\n的\tde\t10000000\n";
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_english(WordList::parse("SM\tsm\t3700\n").unwrap())
        .with_learner(Box::new(WordLearner::default()));

    engine.set_input("smde");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "SM的");
    assert_eq!(items[1].text, "什么的");
    engine.commit(&items[1]);

    engine.set_input("smde");
    assert_eq!(texts_of(&engine)[0], "什么的");

    // 别的键照旧比分
    engine.set_input("smdede");
    assert!(texts_of(&engine)[0].starts_with("SM"));
    engine.clear();

    // 其实是选错了：删掉改打英文头，那次选择退回去，混输恢复
    for _ in 0..3 {
        engine.note_backspace();
    }
    engine.set_input("sm");
    let items = engine.query().unwrap().candidates.items;
    engine.commit(items.iter().find(|c| c.text == "SM").unwrap());
    engine.set_input("smde");
    assert_eq!(texts_of(&engine)[0], "SM的");
}
