//! 中文串里夹英文的测试。

use qingjian_dictionary::{Dictionary, WordList};

use super::*;
use crate::Learner;
use crate::sentence::LanguageModel;

#[test]
fn acronym_whitelist_is_sorted_and_excludes_common_function_words() {
    assert!(COMMON_TWO_LETTER_ACRONYMS.windows(2).all(|w| w[0] < w[1]));
    for acronym in ["id", "ip", "pr", "ai", "ui", "os"] {
        assert!(is_two_letter_acronym(acronym, Some(acronym)));
    }
    for common in ["to", "it", "in", "is", "on", "go", "at", "do"] {
        assert!(!is_two_letter_acronym(common, Some(common)));
    }
}

#[test]
fn lowercase_id_acronym_and_three_letter_api_compete_in_english_mix() {
    struct Lm;
    impl LanguageModel for Lm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "我的") => Some(-7.3),
                (None, "我") => Some(-5.0),
                (Some("我"), "得") => Some(-6.0),
                (Some("得"), "多") => Some(-6.1),
                (Some("我的"), "阿") => Some(-12.0),
                (Some("阿"), "皮") => Some(-10.0),
                _ => None,
            }
        }
    }
    let dict = Dictionary::parse(
        "我的\two de\t500000\n我\two\t900000\n的\tde\t800000\n得\tdei\t200000\n多\tduo\t200000\n阿\ta\t10000\n皮\tpi\t10000\n",
    )
    .unwrap();
    // 故意把词表里的 `id` 写成小写，验证 2 字母缩写识别不再耦合词库大小写；
    // 同时验证 3 字母全大写缩写 `API`（虽可切 `a pi`）仍可进入混输比分赢过「我的阿皮」。
    let english = WordList::parse("id\tid\t4610\nAPI\tapi\t4500\n").unwrap();
    let mut engine = Engine::new(dict)
        .with_language_model(Box::new(Lm))
        .with_english(english);

    engine.set_input("wodeid");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的id");

    engine.set_input("wodeapi");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的API");
}

#[test]
fn shifted_compose_letters_adapt_case_in_mixed_tail_and_head() {
    let dict = Dictionary::parse("我的\two de\t500000\n浏览器\tliu lan qi\t50000\n").unwrap();
    let english =
        WordList::parse("ID\tid\t4610\nrust\trust\t4300\nFirefox\tfirefox\t4500\n").unwrap();
    let mut engine = Engine::new(dict).with_english(english);

    // 未按 Shift：保留词表默认规范写法
    engine.set_input("wodeid");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的ID");

    // 主动按 Shift 敲出 `wodeId`：尊重用户显式大小写
    engine.clear();
    for ch in "wode".chars() {
        engine.push(ch);
    }
    engine.composition.push_shifted('I');
    engine.push('d');
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的Id");

    // 主动按 Shift 敲出 `wodeRUST`：全大写
    engine.clear();
    for ch in "wode".chars() {
        engine.push(ch);
    }
    for ch in "RUST".chars() {
        engine.composition.push_shifted(ch);
    }
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的RUST");

    // 句首英文头主动按 Shift 敲 `FIREFOXliulanqi`：整句和英文头候选都尊重显式大写
    engine.clear();
    for ch in "FIREFOX".chars() {
        engine.composition.push_shifted(ch);
    }
    for ch in "liulanqi".chars() {
        engine.push(ch);
    }
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "FIREFOX浏览器");
    assert!(items.iter().any(|c| c.text == "FIREFOX"));
}

#[test]
fn trailing_two_initials_are_not_penalized_into_two_letter_acronym() {
    struct Lm;
    impl LanguageModel for Lm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "我是") => Some(-7.5),
                (Some("我是"), "没得") => Some(-9.5),
                (Some("我是"), "买的") => Some(-10.0),
                _ => None,
            }
        }
        fn is_empty(&self) -> bool {
            false
        }
    }
    let dict =
        Dictionary::parse("我是\two shi\t500000\n没得\tmei de\t100000\n买的\tmai de\t80000\n")
            .unwrap();
    let english = WordList::parse("MD\tmd\t4500\n").unwrap();
    let mut engine = Engine::new(dict)
        .with_language_model(Box::new(Lm))
        .with_english(english);
    engine.set_input("woshimd");
    let top = engine.query().unwrap().candidates.items[0].text.clone();
    assert_eq!(
        top, "我是没得",
        "尊重边界的末尾双声母简拼（wo'shi'm'd）不得因 2 字母缩写罚分变成「我是MD」"
    );
}

#[test]
fn personal_english_and_split_mixed_selection_make_duanhash_learnable() {
    use std::collections::HashMap;

    #[derive(Default)]
    struct MixedLearning {
        counts: HashMap<String, u32>,
        choices: HashMap<(String, String), u32>,
        english_counts: HashMap<String, u32>,
        english_list: Option<WordList>,
    }
    impl MixedLearning {
        fn rebuild_english(&mut self) {
            let tsv: String = self
                .english_counts
                .iter()
                .map(|(w, &c)| format!("{w}\t{}\t{c}\n", w.to_ascii_lowercase()))
                .collect();
            self.english_list = (!tsv.is_empty()).then(|| WordList::parse(&tsv).unwrap());
        }
    }
    impl crate::Learner for MixedLearning {
        fn record(&mut self, candidate: &crate::Candidate) {
            *self.counts.entry(candidate.text.clone()).or_default() += 1;
        }
        fn weight(&self, text: &str) -> u32 {
            self.counts.get(text).copied().unwrap_or(0)
        }
        fn record_choice(&mut self, input: &str, _reading: &str, text: &str) {
            *self
                .choices
                .entry((input.to_owned(), text.to_owned()))
                .or_default() += 1;
        }
        fn unrecord_choice(&mut self, input: &str, _reading: &str, text: &str) {
            if let Some(c) = self.choices.get_mut(&(input.to_owned(), text.to_owned())) {
                *c = c.saturating_sub(1);
            }
        }
        fn choice_weight(&self, input: &str, text: &str) -> u32 {
            self.choices
                .get(&(input.to_owned(), text.to_owned()))
                .copied()
                .unwrap_or(0)
        }
        fn has_choices_for(&self, input: &str) -> bool {
            self.choices.iter().any(|((k, _), &v)| k == input && v > 0)
        }
        fn learn_english(&mut self, word: &str) {
            *self.english_counts.entry(word.to_owned()).or_default() += 1;
            self.rebuild_english();
        }
        fn user_english(&self) -> Option<&WordList> {
            self.english_list.as_ref()
        }
    }

    struct Lm;
    impl LanguageModel for Lm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "断崖式") => Some(-14.0),
                (None, "段") => Some(-9.5),
                (None, "短") => Some(-10.0),
                _ => None,
            }
        }
        fn is_empty(&self) -> bool {
            false
        }
    }

    let dict = Dictionary::parse(
        "断崖式\tduan ya shi\t50000\n段\tduan\t80000\n短\tduan\t60000\n哈\tha\t5000\n是\tshi\t50000\n",
    )
    .unwrap();
    let english = WordList::parse("hash\thash\t3600\n").unwrap();
    let mut engine = Engine::new(dict)
        .with_language_model(Box::new(Lm))
        .with_english(english)
        .with_learner(Box::new(MixedLearning::default()));

    // 冷启动：静态下「断崖式」领先「段hash」，且未学过 `hash` 时不强塞混输
    engine.set_input("duanhash");
    let cold: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(cold[0], "断崖式");

    // 1. 用户手动分两步在 `duanhash` 里选「短」+「hash」
    let duan = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "短")
        .unwrap();
    engine.commit(&duan);
    let hash = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "hash")
        .unwrap();
    assert_eq!(engine.commit(&hash), "短hash");

    // 下次再打 `duanhash`，直接记住「短hash」并排第 1 位
    engine.set_input("duanhash");
    let learned_top = engine.query().unwrap().candidates.items[0].text.clone();
    assert_eq!(
        learned_top, "短hash",
        "同段手选「短」+「hash」后，下次打 duanhash 应直接出「短hash」"
    );

    // 2. 如果紧接着退格删掉并改打 `duanhash` 选「断崖式」，应撤回「短hash」的选择记忆
    engine.clear();
    for _ in 0..4 {
        engine.note_backspace();
    }
    engine.set_input("duanhash");
    let plain_cand = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "断崖式")
        .unwrap();
    engine.commit(&plain_cand);
    assert_eq!(
        engine.learner.choice_weight("duanhash", "短hash"),
        0,
        "退格撤回后中英组合选择记忆应归零"
    );

    // 3. 即使没选过 `duanhash` 组合，只要用户至少打过 2 次 `hash`（进了个人英文词表）且选过 `短`，
    // 再次打 `duanhash` 时 `短hash` 也会作为备选（或经个人英文加成直接胜出）出现
    engine.clear();
    engine.set_input("hash");
    let hash_again = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "hash")
        .unwrap();
    engine.commit(&hash_again);

    engine.set_input("duanhash");
    let items: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(2)
        .map(|c| c.text)
        .collect();
    assert!(
        items.iter().any(|t| t == "短hash"),
        "学过至少 2 次个人英文词 hash 后，duanhash 前两位应出现「短hash」: {items:?}"
    );
}

#[test]
fn personal_pinyin_like_english_does_not_hijack_nailong_or_gangwangshuole() {
    // 个人英文词表里混进了完整拼音（如 `long`、`shuole`）且非已知缩写时，
    // 既不拿个人加成、也不补第 2 位混输备选；`nailong` 与 `gangwangshuole` 的首位与第 2 位都不得被混输占掉。
    struct PollutedPersonal(WordList);
    impl Learner for PollutedPersonal {
        fn record(&mut self, _candidate: &crate::Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn user_english(&self) -> Option<&WordList> {
            Some(&self.0)
        }
    }
    struct Lm;
    impl LanguageModel for Lm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "奶龙") => Some(-11.0),
                (None, "乃") => Some(-10.0),
                (None, "刚") => Some(-6.0),
                (Some("刚"), "忘") => Some(-5.0),
                (Some("忘"), "说了") => Some(-5.0),
                (None, "钢网") => Some(-10.5),
                (Some("钢网"), "说了") => Some(-9.5),
                _ => None,
            }
        }
        fn is_empty(&self) -> bool {
            false
        }
    }

    let dict = Dictionary::parse(
        "奶龙\tnai long\t50000\n奶\tnai\t30000\n乃\tnai\t20000\n龙\tlong\t40000\n\
         刚\tgang\t50000\n忘\twang\t40000\n说了\tshuo le\t60000\n钢网\tgang wang\t20000\n",
    )
    .unwrap();
    let shipped = WordList::parse("long\tlong\t5400\n").unwrap();
    let personal = WordList::parse("long\tlong\t5\nshuole\tshuole\t5\n").unwrap();
    let mut engine = Engine::new(dict)
        .with_language_model(Box::new(Lm))
        .with_english(shipped)
        .with_learner(Box::new(PollutedPersonal(personal)));

    for (input, expected_top) in [("nailong", "奶龙"), ("gangwangshuole", "刚忘说了")] {
        engine.set_input(input);
        let top2: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .take(2)
            .map(|c| c.text)
            .collect();
        assert_eq!(
            top2[0], expected_top,
            "{input} 首位不应被混输占掉: {top2:?}"
        );
        assert!(
            top2.iter()
                .all(|t| !t.bytes().any(|b| b.is_ascii_alphabetic())),
            "{input} 前两位均不应出现混输候选: {top2:?}"
        );
    }
}

#[test]
fn personal_only_english_kubectl_wins_and_typo_xainzai_checked() {
    struct PersonalOnly(WordList);
    impl Learner for PersonalOnly {
        fn record(&mut self, _candidate: &crate::Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn user_english(&self) -> Option<&WordList> {
            Some(&self.0)
        }
    }
    struct Lm;
    impl LanguageModel for Lm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "用") => Some(-6.5),
                (None, "我") => Some(-5.0),
                (Some("我"), "现在") => Some(-5.5),
                (None, "现在") => Some(-6.5),
                _ => None,
            }
        }
        fn is_empty(&self) -> bool {
            false
        }
    }

    let dict = Dictionary::parse(
        "用\tyong\t60000\n我\two\t90000\n现在\txian zai\t70000\n现\txian\t30000\n在\tzai\t80000\n",
    )
    .unwrap();
    let personal = WordList::parse("kubectl\tkubectl\t5\nxainzai\txainzai\t5\n").unwrap();
    let mut engine = Engine::new(dict)
        .with_language_model(Box::new(Lm))
        .with_english(WordList::parse("rust\trust\t5000\n").unwrap())
        .with_learner(Box::new(PersonalOnly(personal)));

    // 随包词表未收的个人英文词 `kubectl` 与随包词同等对待，`yongkubectl` 首位直接出「用kubectl」
    engine.set_input("yongkubectl");
    let kubectl_top = engine.query().unwrap().candidates.items[0].text.clone();
    assert_eq!(kubectl_top, "用kubectl");

    // 个人表里混入敲错的 `xainzai` 时，整段拼写纠错 `woxianzai` 仍压过混输，`woxainzai` 前两位不出「我xainzai」
    engine.set_input("woxainzai");
    let xainzai_top2: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(2)
        .map(|c| c.text)
        .collect();
    assert_eq!(xainzai_top2, ["我现在", "我"]);
}

#[test]
fn personal_english_fallback_requires_two_uses_and_close_score() {
    struct PersonalUses(WordList);
    impl Learner for PersonalUses {
        fn record(&mut self, _candidate: &crate::Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn user_english(&self) -> Option<&WordList> {
            Some(&self.0)
        }
    }
    struct Lm;
    impl LanguageModel for Lm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                // `youpan`：硬劈 `yo + upan` 静态惨败（落后 > 11 nat）
                (None, "又胖") => Some(-9.0),
                (None, "优盘") => Some(-9.5),
                (None, "有盘") => Some(-10.0),
                (None, "哟") => Some(-10.5),
                (None, "有") => Some(-5.5),
                (Some("有"), "盘") => Some(-6.0),
                // `duanhash`：中文三字句略领先于混输（落差约 1.9～2.9 nat，在 4.5 nat 惜败区间内）
                (None, "段") => Some(-7.5),
                (None, "断") => Some(-5.0),
                (None, "哈") => Some(-8.0),
                (None, "是") => Some(-8.0),
                (Some("断"), "哈") => Some(-5.0),
                (Some("哈"), "是") => Some(-4.5),
                _ => None,
            }
        }
        fn is_empty(&self) -> bool {
            false
        }
    }

    let make_engine = |word: &str, uses: u32| {
        let dict = Dictionary::parse(
            "又胖\tyou pan\t60000\n优盘\tyou pan\t50000\n有盘\tyou pan\t30000\n\
             哟\tyo\t40000\n有\tyou\t80000\n盘\tpan\t40000\n\
             段\tduan\t60000\n断\tduan\t50000\n哈\tha\t20000\n是\tshi\t50000\n",
        )
        .unwrap();
        let personal = WordList::parse(&format!("{word}\t{word}\t{uses}\n")).unwrap();
        Engine::new(dict)
            .with_language_model(Box::new(Lm))
            .with_english(WordList::parse("hash\thash\t3600\n").unwrap())
            .with_learner(Box::new(PersonalUses(personal)))
    };

    // 1. 惨败硬劈：`upan` 即使在个人表里用过 1 次、2 次甚至 5 次，`youpan` 前 3 位都不得出现「哟upan」
    for uses in [1, 2, 5] {
        let mut engine = make_engine("upan", uses);
        engine.set_input("youpan");
        let top3: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .take(3)
            .map(|c| c.text)
            .collect();
        assert!(
            top3.iter()
                .all(|t| !t.bytes().any(|b| b.is_ascii_alphabetic())),
            "youpan 硬劈惨败时即使 upan 用过 {uses} 次也不应出现混输: {top3:?}"
        );
    }

    // 2. 惜败场景：`hash` 只用过 1 次时不兜底，`duanhash` 前 3 位不出现混输
    let mut once = make_engine("hash", 1);
    once.set_input("duanhash");
    let top3_once: Vec<String> = once
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(3)
        .map(|c| c.text)
        .collect();
    assert!(
        top3_once
            .iter()
            .all(|t| !t.bytes().any(|b| b.is_ascii_alphabetic())),
        "hash 只用过 1 次时 duanhash 前 3 位不应出现兜底混输: {top3_once:?}"
    );

    // 3. 惜败场景：`hash` 用过 2 次且分差在上限内时，可兜底出现在前 3 位
    let mut twice = make_engine("hash", 2);
    twice.set_input("duanhash");
    let top3_twice: Vec<String> = twice
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(3)
        .map(|c| c.text)
        .collect();
    assert!(
        top3_twice.iter().any(|t| t == "断hash" || t == "段hash"),
        "hash 用过 2 次且惜败时 duanhash 前 3 位应允许出现兜底混输: {top3_twice:?}"
    );
}
