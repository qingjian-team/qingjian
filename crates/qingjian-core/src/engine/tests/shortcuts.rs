//! 时间日期快捷写法、表达式模式与模式键开关。

use super::*;

#[test]
fn vcol_swatch_is_set_from_the_color_query_with_its_alpha() {
    let mut engine = self::engine();
    engine.set_input("vcol;#ff880080");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "#ff8800");
    assert_eq!(
        query.swatch,
        Some([255, 136, 0, 128]),
        "透明度要保留在色块里"
    );

    engine.set_input("vcol;rgb(255,136,0)");
    assert_eq!(engine.query().unwrap().swatch, Some([255, 136, 0, 255]));
    engine.set_input("vcol;red");
    assert_eq!(engine.query().unwrap().swatch, Some([255, 0, 0, 255]));

    engine.set_input("v1+2");
    assert_eq!(engine.query().unwrap().swatch, None);
}

#[test]
fn a_custom_phrase_that_looks_like_a_color_gets_no_swatch() {
    let mut engine = self::engine();
    engine
        .set_custom_phrases(vec![crate::CustomPhrase::new("ee", "#bad")])
        .unwrap();
    engine.set_input("ee");
    let query = engine.query().unwrap();
    assert!(query.candidates.items.iter().any(|c| c.text == "#bad"));
    assert_eq!(query.swatch, None, "不是 vcol 查询就不画色块");
}

#[test]
fn standalone_calendar_shortcuts_precede_dictionary_words_when_switched_on() {
    let mut engine =
        Engine::new(Dictionary::parse("世纪\tshi ji\t1000\n日期\tri qi\t1000\n").unwrap());
    engine.set_calendar_shortcuts_first(true);
    for (input, minimum) in [("rq", 17), ("sj", 18), ("jq", 24), ("xq", 3), ("jr", 23)] {
        engine.set_input(input);
        let items = engine.query().unwrap().candidates.items;
        assert!(
            items
                .iter()
                .take_while(|c| c.kind == CandidateKind::Shortcut)
                .count()
                >= minimum,
            "{input}"
        );
    }
    // 输入没打完（`sji`）、末尾带分隔符（`sj'`）这两种边界不受开关影响
    engine.set_input("sji");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "世纪");
    engine.set_input("sj'");
    assert_eq!(
        engine.query().unwrap().candidates.items[0].kind,
        CandidateKind::Shortcut
    );
}

#[test]
fn full_pinyin_keyword_brings_its_shortcuts() {
    let mut engine = Engine::new(Dictionary::parse(KEYWORDS).unwrap());
    engine.set_input("shijian");
    let all: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(all[0], "时间");
    assert!(all[1].contains(':'), "时间之后紧跟现在的时间：{all:?}");
    // 一组写法只出一遍；多出来的写法垫到末尾，不挤走第一页的词
    assert_eq!(all.iter().take(4).filter(|t| t.contains(':')).count(), 2);
    let unique: std::collections::HashSet<_> = all.iter().collect();
    assert_eq!(unique.len(), all.len(), "候选不该重复：{all:?}");
    // 多出来的写法垫在末尾，不占第一页：这条样本里 `shijian` 的整句之后还有别的词
    assert!(
        all.iter().skip(4).any(|t| t.contains(':')),
        "第十条之后还该有写法：{all:?}"
    );
}

#[test]
fn expression_mode_skips_pinyin_and_evaluates() {
    let mut engine = self::engine();
    assert!(!engine.expression_mode());
    engine.set_input("v1+2");
    assert!(engine.expression_mode());
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "v1+2");
    assert_eq!(query.marked_cursor(), 4);
    assert_eq!(query.candidates.items[0].text, "3");
    assert_eq!(query.candidates.items[0].kind, CandidateKind::Shortcut);
    assert_eq!(query.candidates.items[1].text, "1+2=3");
    let result = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&result), "3");
    assert!(engine.composition().is_empty());

    // 只有 v：候选为空但不报错，preedit 照显示
    engine.set_input("v");
    let query = engine.query().unwrap();
    assert!(query.candidates.items.is_empty());
    assert_eq!(query.marked_text(), "v");

    // v 开头的英文词仍能混输
    let words = WordList::parse("very\tvery\t4800\n").unwrap();
    let mut engine = self::engine().with_english(words);
    engine.set_input("very");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "very");
    assert_eq!(query.candidates.items[0].kind, CandidateKind::English);
}

/// 单打 `sj` 时缺省词在前；打开 `[general] calendar_shortcuts_first` 之后整组时间写法才压到前面。
#[test]
fn calendar_group_goes_first_only_when_the_option_is_on() {
    // 自带几个 `sj` 能打出来的词：样例词库里没有它们，整组写法会把整页占满
    let words = "手机\tshou ji\t9000\n时间\tshi jian\t8000\n世界\tshi jie\t7000\n";
    let mut engine = Engine::new(Dictionary::parse(words).unwrap());
    let texts = |engine: &Engine| {
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|candidate| candidate.text)
            .collect::<Vec<_>>()
    };

    engine.set_input("sj");
    let default_order = texts(&engine);
    assert!(
        default_order.iter().take(3).any(|text| text == "手机"),
        "缺省词在前，整组不抢位置：{default_order:?}"
    );

    engine.set_calendar_shortcuts_first(true);
    engine.set_input("sj");
    let grouped = texts(&engine);
    assert!(
        grouped
            .iter()
            .take(3)
            .any(|text| text.contains('-') || text.contains(':')),
        "打开之后整组排在最前：{grouped:?}"
    );
}

#[test]
fn disabling_calendar_shortcuts_suppresses_abbreviations_but_keeps_v_mode_and_keywords() {
    // #1333：关掉 calendar_shortcuts 后，rq / sj / xq / jq / jr 不再插入快捷候选（即使 calendar_shortcuts_first = true），
    // 但 v 模式、叹词 ng 以及全拼「时间」关键词扩展仍正常工作；双拼下默认也不按原键触发日历缩写。
    let words = concat!(
        "就\tjiu\t9000\n",
        "旧\tjiu\t8000\n",
        "久\tjiu\t7000\n",
        "九\tjiu\t6000\n",
        "手机\tshou ji\t9000\n",
        "时间\tshi jian\t8000\n",
        "日期\tri qi\t8000\n",
        "嗯\teng\t100\n",
    );
    let mut engine = Engine::new(Dictionary::parse(words).unwrap());
    engine.set_calendar_shortcuts(false);
    engine.set_calendar_shortcuts_first(true);

    for code in ["rq", "sj", "xq", "jq", "jr"] {
        engine.set_input(code);
        let items = engine.query().unwrap().candidates.items;
        assert!(
            items.iter().all(|c| c.kind != CandidateKind::Shortcut),
            "{code} 关闭日历缩写后不应出 Shortcut：{items:?}"
        );
    }

    // 叹词 ng、v 模式与全拼「时间」扩展不受影响
    engine.set_input("ng");
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .any(|c| c.text == "嗯")
    );
    engine.set_input("v1+2");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "3");
    engine.set_input("shijian");
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .any(|c| c.kind == CandidateKind::Shortcut)
    );

    // 双拼下即使 calendar_shortcuts = true，jq（小鹤 jiu）也不应插入节气候选打断高频单字
    let mut sp = Engine::new(Dictionary::parse(words).unwrap());
    sp.set_shuangpin(Some(crate::ShuangpinScheme::Xiaohe));
    sp.set_input("jq");
    let sp_items = sp.query().unwrap().candidates.items;
    let sp_texts: Vec<&str> = sp_items.iter().take(4).map(|c| c.text.as_str()).collect();
    assert_eq!(sp_texts, ["就", "旧", "久", "九"]);
    assert!(sp_items.iter().all(|c| c.kind != CandidateKind::Shortcut));
}

#[test]
fn disabling_question_or_expression_key_allows_english_completions() {
    // #1353：关闭问字模式键（question = ""）后，u 开头英文前缀（如 unfortun）不再进问字模式，
    // 直接走英文词与联想补全；关闭表达式模式键（expression = ""）同理；双拼下也不再吃 Shift+U。
    let english = WordList::parse(
        "unfortunate\tunfortunate\t5000\n\
         unfortunately\tunfortunately\t5500\n\
         very\tvery\t6000\n\
         version\tversion\t5200\n",
    )
    .unwrap();
    let mut engine =
        Engine::new(Dictionary::parse("你好\tni hao\t9000\n").unwrap()).with_english(english);
    engine.set_mode_keys(ModeKeys {
        expression: ModeKeys::DISABLED,
        question: ModeKeys::DISABLED,
        question_mark: false,
    });

    engine.set_input("unfortun");
    let query = engine.query().unwrap();
    assert!(!engine.question_mode());
    let texts: Vec<&str> = query
        .candidates
        .items
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert!(texts.contains(&"unfortunately"), "{texts:?}");

    engine.set_input("vers");
    let query = engine.query().unwrap();
    assert!(!engine.expression_mode());
    let texts: Vec<&str> = query
        .candidates
        .items
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert!(texts.contains(&"version"), "{texts:?}");

    engine.set_shuangpin(Some(crate::ShuangpinScheme::Xiaohe));
    assert!(!engine.takes_mode_letter('U'));
    assert!(!engine.takes_mode_letter('V'));
}
