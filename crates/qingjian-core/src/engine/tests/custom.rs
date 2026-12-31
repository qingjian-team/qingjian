use super::*;
use crate::{CandidateLayout, CustomPhrase};

fn phrase(code: &str, weight: u32, text: &str) -> CustomPhrase {
    CustomPhrase {
        weight,
        ..CustomPhrase::new(code, text)
    }
}

#[test]
fn custom_positions_survive_normal_candidates_and_cloud() {
    let mut e = xiaohe();
    e.set_custom_phrases(vec![phrase("ee", 10, "："), phrase("ee", 10, "；")])
        .unwrap();
    e.set_input("ee");
    for _ in 0..3 {
        let q = e.query().unwrap();
        assert_eq!(q.candidates.items[0].text, "：");
        assert_eq!(q.candidates.items[1].text, "；");
        let mut layout = CandidateLayout::new(q.candidates.items, 2, 2);
        layout.set_cloud(vec![Candidate {
            text: "云".into(),
            kind: CandidateKind::Cloud,
            syllables: vec![],
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        }]);
        assert_eq!(layout.candidate(1).unwrap().text, "；");
    }
    let c = e.query().unwrap().candidates.items[1].clone();
    assert_eq!(e.commit(&c), "；");
    assert!(e.composition().text().is_empty());
}

#[test]
fn heavier_phrases_go_first_and_ties_keep_their_order() {
    let mut e = engine();
    e.set_custom_phrases(vec![
        phrase("dz", 5, "乙"),
        phrase("dz", 20, "甲"),
        phrase("dz", 5, "丙"),
    ])
    .unwrap();
    e.set_input("dz");
    let items = e.query().unwrap().candidates.items;
    let texts: Vec<_> = items.iter().take(3).map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["甲", "乙", "丙"]);
    assert_eq!(items[2].kind, CandidateKind::Custom(3));
    assert!(
        items[3..]
            .iter()
            .all(|c| !matches!(c.kind, CandidateKind::Custom(_)))
    );
}

#[test]
fn english_mode_uses_custom_phrases_too() {
    // #763：`dont` → don't 在英文模式（Caps Lock 亮着）下也该生效，且排第一
    let words =
        WordList::parse("dont\tdont\t5000\ndone\tdone\t4000\ndonate\tdonate\t3000\n\t").unwrap();
    let mut e = engine().with_english(words);
    e.set_english_mode(true);
    e.set_custom_phrases(vec![phrase("dont", 10, "don't")])
        .unwrap();
    e.set_input("dont");
    let items = e.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "don't");
    assert_eq!(items[0].kind, CandidateKind::Custom(1));
    // 空格上屏首选就是短语
    assert_eq!(e.commit(&items[0]), "don't");
    // 别的输入不受影响
    e.set_input("don");
    let items = e.query().unwrap().candidates.items;
    assert!(
        items.iter().all(|c| c.kind != CandidateKind::Custom(1)),
        "{items:?}"
    );
}

#[test]
fn a_phrase_hides_the_same_word_among_normal_candidates() {
    let mut e = engine();
    e.set_input("kaifa");
    let word = e.query().unwrap().candidates.items[0].text.clone();
    e.set_custom_phrases(vec![phrase("kaifa", 10, &word)])
        .unwrap();
    e.set_input("kaifa");
    let items = e.query().unwrap().candidates.items;
    assert_eq!(items[0].kind, CandidateKind::Custom(1));
    assert_eq!(items.iter().filter(|c| c.text == word).count(), 1);
}

#[test]
fn custom_conflicts_reject_update_and_disabled_rules_stay_disabled() {
    let mut e = engine();
    e.set_custom_phrases(vec![phrase("aa", 1, "，")]).unwrap();
    assert!(
        e.set_custom_phrases(vec![phrase("aa", 1, "，"), phrase("aa", 3, "，")])
            .is_err()
    );
    e.set_input("aa");
    assert_eq!(e.query().unwrap().candidates.items[0].text, "，");
    let mut disabled = phrase("prompt", 1, "不启用");
    disabled.enabled = false;
    e.set_custom_phrases(vec![disabled]).unwrap();
    e.set_input("prompt");
    assert!(
        e.query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|c| c.text != "不启用")
    );
}

#[test]
fn custom_long_text_and_exact_keys() {
    let mut e = engine();
    let text = format!("{}\n  end ", "长文本".repeat(12000));
    e.set_custom_phrases(vec![phrase("abcdefghij", 3, &text)])
        .unwrap();
    e.set_input("abcdefghij");
    let query = e.query().unwrap();
    let layout = CandidateLayout::new(query.candidates.items, 9, 2);
    let c = layout.candidate(0).unwrap().clone();
    assert_eq!(e.commit(&c), text);
    e.set_custom_phrases(vec![phrase("ii", 3, "目标")]).unwrap();
    e.set_input("ii");
    let layout = CandidateLayout::new(e.query().unwrap().candidates.items, 9, 2);
    assert_eq!(layout.candidate(0).unwrap().text, "目标");
    assert!(layout.local().iter().all(|c| !c.text.is_empty()));
    assert!(
        e.last_query
            .borrow()
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .all(|s| !s.is_empty())
    );
    assert_eq!(e.composition().text(), "ii");
}

#[test]
fn punctuation_mode_does_not_change_custom_text() {
    let mut e = engine();
    e.set_full_width_punctuation(false);
    for c in [',', ';', ':', 'a', '1'] {
        assert_eq!(e.punctuate(c), None);
    }
    e.set_custom_phrases(vec![phrase("bb", 1, "；")]).unwrap();
    e.set_input("bb");
    let c = e.query().unwrap().candidates.items[0].clone();
    assert_eq!(e.commit(&c), "；");
    e.set_full_width_punctuation(true);
    assert_eq!(e.punctuate(';'), Some("；"));
}

// #893：写代码要的 ` 可以指定在中文模式下保持半角，别的标点照转
#[test]
fn listed_symbols_stay_half_width() {
    let mut e = engine();
    assert_eq!(e.punctuate('`'), Some("·"));
    e.set_half_width_symbols("`;a");
    assert_eq!(e.punctuate('`'), None);
    assert_eq!(e.punctuate(';'), None);
    assert_eq!(e.punctuate(','), Some("，"));
    e.set_half_width_symbols("");
    assert_eq!(e.punctuate('`'), Some("·"));
}

// #1460：全角标点下 `/` 与 `\` 都出顿号（与搜狗、微软一致）；切半角原样返回，放进「保持半角」也能留住斜杠。
#[test]
fn slash_maps_to_dunhao_only_when_full_width() {
    let mut e = engine();
    assert_eq!(e.punctuate('/'), Some("、"));
    assert_eq!(e.punctuate('\\'), Some("、"));

    e.set_half_width_symbols("/");
    assert_eq!(e.punctuate('/'), None);

    e.set_half_width_symbols("");
    e.set_full_width_punctuation(false);
    assert_eq!(e.punctuate('/'), None);
    assert_eq!(e.punctuate('\\'), None);
}

// #1022：关了「数字后的句点保持半角」，数字后直接出句号；数字本身与别的标点不受影响
#[test]
fn period_after_digit_follows_the_switch() {
    let mut e = engine();
    let mut after_digit = |enabled: bool| {
        e.set_half_width_period_after_digit(enabled);
        assert_eq!(e.punctuate('3'), None);
        e.note_passthrough('3');
        e.punctuate('.')
    };
    assert_eq!(after_digit(true), None);
    assert_eq!(after_digit(false), Some("。"));
    assert_eq!(after_digit(true), None);
    e.set_half_width_period_after_digit(false);
    e.set_half_width_symbols(".");
    assert_eq!(e.punctuate('.'), None);
}

#[test]
fn custom_exact_codes_override_mode_prefixes_but_not_longer_input() {
    let mut e = engine();
    e.set_custom_phrases(vec![phrase("vv", 2, "固定"), phrase("uu", 1, "文本")])
        .unwrap();
    e.set_input("vv");
    assert!(!e.expression_mode());
    let layout = CandidateLayout::new(e.query().unwrap().candidates.items, 9, 2);
    assert_eq!(layout.candidate(0).unwrap().text, "固定");
    e.set_input("vvv");
    assert!(e.expression_mode());
    assert!(
        e.query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|c| c.text != "固定")
    );
    e.set_input("uu");
    assert!(!e.question_mode());
    e.set_english_mode(true);
    // 英文模式不出含汉字的短语（#763）：按空格上屏中文会顶掉英文候选的语义
    assert!(
        e.query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|c| c.text != "文本")
    );
}

#[test]
fn english_mode_hides_phrases_with_chinese_text() {
    // #763：中文短语（含在中文模式里右键「置顶」按拼音加的那条）不在英文模式出现，
    // 否则英文模式敲 `he` 按空格上屏的就是「和」
    let mut e = engine();
    e.set_custom_phrases(vec![
        phrase("he", 10, "和"),
        phrase("uu", 10, "文本"),
        phrase("dont", 10, "don't"),
    ])
    .unwrap();
    e.set_english_mode(true);
    for (code, hidden) in [("he", "和"), ("uu", "文本")] {
        e.set_input(code);
        let items = e.query().unwrap().candidates.items;
        assert!(
            items.iter().all(|c| c.text != hidden),
            "{code} 不该出「{hidden}」：{items:?}"
        );
    }
    e.set_input("dont");
    assert_eq!(e.query().unwrap().candidates.items[0].text, "don't");
}

#[test]
fn custom_only_query_preserves_raw_preedit_and_logs_custom_source() {
    let mut e = engine();
    e.set_custom_phrases(vec![phrase("ii", 3, "目标")]).unwrap();
    e.set_input("ii");
    let query = e.query().unwrap();
    assert_eq!(query.marked_text(), "ii");
    assert_eq!(query.marked_cursor(), 2);
    assert_eq!(query.candidates.items.len(), 1);
    assert_eq!(query.candidates.items[0].kind, CandidateKind::Custom(1));
    assert_eq!(
        InputSource::from(query.candidates.items[0].kind),
        InputSource::Custom
    );
}

#[test]
fn custom_preview_handles_unicode_controls_and_limits() {
    assert_eq!(CustomPhrase::preview("甲\r\n乙\t🙂尾", 5), "甲↵乙⇥🙂…");
    assert_eq!(CustomPhrase::preview("甲\n乙", 3), "甲↵乙");
    assert_eq!(CustomPhrase::preview("甲", 0), "…");
    assert_eq!(CustomPhrase::preview("", 0), "");
}

/// #800：短语里的时间变量出候选时就换成当时的时间，上屏的与显示的相同；置顶 / 取消置顶仍按带变量的原文认。
#[test]
fn time_variables_expand_in_candidates_but_pins_keep_the_template() {
    let mut e = engine();
    e.set_custom_phrases(vec![
        phrase("rqx", 20, "今天{year}年"),
        phrase("rqx", 10, "{{year}}"),
    ])
    .unwrap();
    e.set_input("rqx");
    let items = e.query().unwrap().candidates.items;
    let year = jiff::ZonedDateTime::now().year();
    assert_eq!(items[0].text, format!("今天{year}年"));
    assert_eq!(items[1].text, "{year}");
    assert_eq!(
        e.pin_target(&items[0]),
        Some(("rqx".to_owned(), "今天{year}年".to_owned()))
    );
    assert_eq!(e.commit(&items[0]), format!("今天{year}年"));
}

/// #1038：置顶的自定义短语参与造词判重，同一拼音下分次选出时不再重复写进用户词表。
#[test]
fn pinned_custom_phrase_prevents_duplicate_user_word() {
    let dict = Dictionary::parse("青\tqing\t500\n简\tjian\t500\n").unwrap();
    let mut e = Engine::new(dict).with_learner(Box::new(WordLearner::default()));
    e.set_custom_phrases(vec![phrase("qingjian", 20, "青简")])
        .unwrap();
    let probe = Candidate {
        text: "青简".to_owned(),
        kind: CandidateKind::Chinese,
        syllables: vec!["qing".to_owned(), "jian".to_owned()],
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    };

    // 分次手选「青」+「简」拼出「青简」，达到自动造词阈值；因已有同码自定义短语，不应再写进用户词表
    for _ in 0..3 {
        e.set_input("qingjian");
        let first = e
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "青")
            .unwrap();
        e.commit(&first);
        let second = e
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "简")
            .unwrap();
        e.commit(&second);
    }
    assert!(
        !e.is_user_word(&probe),
        "已置顶为自定义短语的词不应重复造进用户词表"
    );

    // 停用该自定义短语后再选一次即正常造进用户词表
    let mut disabled = phrase("qingjian", 20, "青简");
    disabled.enabled = false;
    e.set_custom_phrases(vec![disabled]).unwrap();
    e.set_input("qingjian");
    let first = e
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "青")
        .unwrap();
    e.commit(&first);
    let second = e
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "简")
        .unwrap();
    e.commit(&second);
    assert!(
        e.is_user_word(&probe),
        "停用自定义短语后应可正常造进用户词表"
    );
}

#[test]
fn custom_phrase_optional_position_inserts_at_slot_and_clamps_to_end() {
    let dict =
        Dictionary::parse("开发\tkai fa\t5000\n开饭\tkai fan\t3000\n开\tkai\t4000\n发\tfa\t4000\n")
            .unwrap();
    let mut e = Engine::new(dict);
    let mut pos2_low = phrase("kaifa", 10, "第二位低权");
    pos2_low.position = Some(2);
    let mut pos2_high = phrase("kaifa", 30, "第二位高权");
    pos2_high.position = Some(2);
    let mut pos9 = phrase("kaifa", 10, "顺延末尾");
    pos9.position = Some(9);

    e.set_custom_phrases(vec![pos2_low, pos2_high, pos9])
        .unwrap();
    e.set_input("kaifa");
    let items = e.query().unwrap().candidates.items;
    let texts: Vec<&str> = items.iter().map(|c| c.text.as_str()).collect();
    // 第 1 位保持普通候选「开发」，第 2、3 位按同位权重降序放「第二位高权」「第二位低权」，pos=9 超出候选数顺延末尾不留空槽
    assert_eq!(texts[0], "开发", "{texts:?}");
    assert_eq!(texts[1], "第二位高权", "{texts:?}");
    assert_eq!(texts[2], "第二位低权", "{texts:?}");
    assert_eq!(texts.last().copied(), Some("顺延末尾"), "{texts:?}");

    // 布局层不会因 pos=9 留出中间空槽
    let layout = CandidateLayout::new(items, 5, 0);
    assert!(
        layout
            .cells()
            .iter()
            .all(|c| !matches!(c, crate::Cell::Empty)),
        "顺延末尾后不应产生空槽"
    );
}

#[test]
fn custom_phrase_comment_and_chinese_glossary_annotate_without_foreign_translator() {
    let dict = Dictionary::parse("恰纳加菜\tqia na jia cai\t1000\n敲\tqiao\t5000\n").unwrap();
    let mut e = Engine::new(dict);

    let mut gloss = crate::ChineseGlossary::new();
    gloss.insert("敲", "从高处向下打");
    gloss.insert("恰纳加菜", "词典默认释义");
    e.set_chinese_glossary(gloss);

    let mut custom = phrase("qnjc", 10, "恰纳加菜");
    custom.comment = Some("〔~ 土耳其的一个地方，特洛伊遗址所在地〕".to_owned());
    e.set_custom_phrases(vec![custom]).unwrap();

    // 默认未开启外语学习（NoTranslator）时，自定义短语自带注释优先展示
    e.set_input("qnjc");
    let mut query = e.query().unwrap();
    e.annotate(&mut query.candidates);
    assert_eq!(query.candidates.items[0].text, "恰纳加菜");
    assert_eq!(
        query.candidates.items[0].comment.as_deref(),
        Some("〔~ 土耳其的一个地方，特洛伊遗址所在地〕")
    );

    // 普通中文单字命中中文词条释义表，同样独立于外语学习开关展示
    e.set_input("qiao");
    let mut query = e.query().unwrap();
    e.annotate(&mut query.candidates);
    let qiao = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "敲")
        .unwrap();
    assert_eq!(qiao.comment.as_deref(), Some("从高处向下打"));
}

#[test]
fn stored_text_finds_variable_template_even_with_custom_position() {
    let dict = Dictionary::parse("测试\tce shi\t5000\n").unwrap();
    let mut e = Engine::new(dict);
    let mut timed = phrase("ceshi", 10, "{year}年");
    timed.position = Some(2);
    e.set_custom_phrases(vec![timed]).unwrap();
    e.set_input("ceshi");
    let items = e.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "测试");
    assert_eq!(items[1].kind, CandidateKind::Custom(2));
    assert_eq!(
        e.pin_target(&items[1]),
        Some(("ceshi".to_owned(), "{year}年".to_owned()))
    );
}

#[test]
fn stored_text_finds_the_template_after_the_clock_moves_on() {
    let mut e = Engine::new(Dictionary::parse("测试\tce shi\t5000\n").unwrap());
    e.set_custom_phrases(vec![
        phrase("ceshi", 20, "固定文字"),
        phrase("ceshi", 10, "{hour}:{minute}:{second} 星期{weekday}"),
    ])
    .unwrap();
    e.set_input("ceshi");
    let mut shown = e.query().unwrap().candidates.items[1].clone();
    shown.text = "1:02:03 星期一".to_owned();
    assert_eq!(
        e.pin_target(&shown),
        Some((
            "ceshi".to_owned(),
            "{hour}:{minute}:{second} 星期{weekday}".to_owned()
        ))
    );
}
