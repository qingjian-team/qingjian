//! 模糊音补充音节：不在标准音节表里的写法（`zuang`、`din`、`len`）按模糊规则切分、查词与上屏。

use super::*;

const FUZZY_DICT: &str = "\
状态\tzhuang tai\t50000
祝安泰\tzhu an tai\t100
窗户\tchuang hu\t50000
双方\tshuang fang\t50000
帅气\tshuai qi\t50000
冷静\tleng jing\t50000
曾经\tceng jing\t40000
疼爱\tteng ai\t50000
特奈\tte nai\t500
定位\tding wei\t50000
一定\tyi ding\t50000
回答\thui da\t50000
黄色\thuang se\t50000
合作\the zuo\t50000
生活\tsheng huo\t50000
人民\tren min\t50000
团购\ttuan gou\t50000
员工\tyuan gong\t50000
宣告\txuan gao\t50000
父爱\tfu ai\t50000
是你啊\tshi ni a\t50000
日俄战争\tri e zhan zheng\t50000
日俄\tri e\t5000
战争\tzhan zheng\t40000
装\tzhuang\t40000
双\tshuang\t40000
定\tding\t40000
冷\tleng\t40000
疼\tteng\t40000
会\thui\t40000
坏\thuai\t30000
怀\thuai\t30000
俩\tlia\t10000
列\tlie\t10000
组\tzu\t20000
苏\tsu\t20000
的\tdi\t20000
乐\tle\t20000
特\tte\t20000
福\tfu\t20000
是\tshi\t30000
你\tni\t30000
啊\ta\t20000
我\two\t30000
的\tde\t30000
组胺\tzu an\t500
苏安\tsu an\t500
江\tjiang\t40000
电\tdian\t40000
";

fn fuzzy_engine(rules: FuzzyRules) -> Engine {
    Engine::new(Dictionary::parse(FUZZY_DICT).unwrap()).with_fuzzy(rules)
}

#[test]
fn fuzzy_virtual_syllables_query_and_commit_cleanly() {
    let mut engine = fuzzy_engine(FuzzyRules::ALL);
    // 即使关闭拼写纠错，模糊音补全切分仍直接命中目标词且不触发纠错
    engine.set_spelling_correction(false);

    for (input, expected, marked) in [
        ("zuangtai", "状态", "zuang'tai"),
        ("cuanghu", "窗户", "cuang'hu"),
        ("suangfang", "双方", "suang'fang"),
        ("suaiqi", "帅气", "suai'qi"),
        ("lenjing", "冷静", "len'jing"),
        ("tenai", "疼爱", "ten'ai"),
        ("dinwei", "定位", "din'wei"),
        ("yidin", "一定", "yi'din"),
        ("fuida", "回答", "fui'da"),
        ("fuangse", "黄色", "fuang'se"),
        ("fezuo", "合作", "fe'zuo"),
        ("shonghuo", "生活", "shong'huo"),
        ("lenmin", "人民", "len'min"),
    ] {
        engine.set_input(input);
        let query = engine.query().unwrap();
        assert!(query.correction.is_none(), "{input}: unexpected correction");
        assert_eq!(
            query.candidates.items[0].text,
            expected,
            "{input}: got {:?}",
            query
                .candidates
                .items
                .iter()
                .take(5)
                .map(|c| &c.text)
                .collect::<Vec<_>>()
        );
        assert_eq!(query.marked_text(), marked, "{input}");
        let top = query.candidates.items[0].clone();
        engine.commit(&top);
        assert!(
            engine.composition().is_empty(),
            "{input}: leftover {:?}",
            engine.composition().text()
        );
    }
}

#[test]
fn fuzzy_virtual_single_syllables_rank_ahead_of_prefix_chars() {
    let mut engine = fuzzy_engine(FuzzyRules::ALL);
    for (input, expected) in [
        ("zuang", "装"),
        ("suang", "双"),
        ("din", "定"),
        ("len", "冷"),
        ("ten", "疼"),
        ("fui", "会"),
    ] {
        engine.set_input(input);
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(
            items[0].text,
            expected,
            "{input}: {:?}",
            items.iter().take(5).map(|c| &c.text).collect::<Vec<_>>()
        );
    }
}

#[test]
fn standard_words_do_not_regress_under_fuzzy_virtual_syllables() {
    let mut engine = fuzzy_engine(FuzzyRules::ALL);
    for (input, expected) in [
        ("tuangou", "团购"),
        ("yuangong", "员工"),
        ("xuangao", "宣告"),
        ("fuai", "父爱"),
        ("shinia", "是你啊"),
        ("riezhanzheng", "日俄战争"),
    ] {
        engine.set_input(input);
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(
            items[0].text,
            expected,
            "{input}: {:?}",
            items.iter().take(5).map(|c| &c.text).collect::<Vec<_>>()
        );
    }
}

#[test]
fn custom_fuzzy_rules_and_toggling_update_virtual_syllable_segmentation() {
    let mut engine = fuzzy_engine(FuzzyRules {
        custom: vec!["zh=j".into(), "ian=iang".into()],
        ..FuzzyRules::default()
    });
    engine.set_input("zhiang");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "江");
    engine.set_input("diang");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "电");

    // 关掉模糊音后补充音节立刻失效
    engine.set_fuzzy(FuzzyRules::default());
    engine.set_input("zuangtai");
    let items = engine.query().unwrap().candidates.items;
    assert!(items.iter().all(|c| c.text != "状态"), "{items:?}");
}

#[test]
fn syllable_editing_and_mixed_shuangpin_respect_fuzzy_virtual_syllables() {
    let mut engine = fuzzy_engine(FuzzyRules {
        z_zh: true,
        ..FuzzyRules::default()
    });
    engine.set_input("zuangtai");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "zuang");
    assert!(engine.delete_syllable_backward());
    assert!(engine.composition().is_empty());

    // 双拼 + 全拼混输下全拼部分也能切出模糊补充音节
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_shuangpin_full_pinyin(true);
    engine.set_input("zuangtai");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "状态");
}
