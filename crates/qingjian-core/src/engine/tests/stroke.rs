use super::*;
use crate::TraditionalVariant;

fn stroke_engine() -> Engine {
    let mut engine = Engine::new(
        Dictionary::parse(
            "中国\tzhong guo\t20000\n中文\tzhong wen\t15000\n中\tzhong\t12000\n国\tguo\t11000\n木\tmu\t5000\n林\tlin\t4000\n水木\tshui mu\t3000\n一\tyi\t30000\n不\tbu\t25000\n在\tzai\t24000\n",
        )
        .unwrap(),
    );
    engine.set_char_tables(SAMPLE_CHARS);
    engine.set_stroke_mode(true);
    engine
}

/// 部首快捷表的笔顺与笔顺表一致（笔顺表没收的部件不比）。
#[test]
fn radicals_agree_with_the_stroke_order_table() {
    let engine = stroke_engine();
    let table = engine.char_tables.get().unwrap();
    for &(label, strokes) in crate::stroke::RADICALS {
        assert!(strokes.chars().all(crate::stroke::is_stroke_unit));
        let known = label.chars().next().and_then(|ch| table.strokes_of(ch));
        assert!(
            known.is_none_or(|known| known == strokes),
            "{label}: {strokes} != {known:?}"
        );
    }
}

#[test]
fn stroke_single_char_exact_and_prefix_ranking() {
    let mut engine = stroke_engine();
    engine.set_input("h");
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "一");
    assert_eq!(query.marked_cursor(), 1);
    assert_eq!(query.candidates.items[0].text, "一");
    let top_texts: Vec<&str> = query
        .candidates
        .items
        .iter()
        .take(15)
        .map(|c| c.text.as_str())
        .collect();
    assert!(
        top_texts.contains(&"不") || top_texts.contains(&"在"),
        "单横前缀应带出高频常用字，实际: {top_texts:?}"
    );

    engine.set_input("hspn");
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "一丨丿丶");
    assert_eq!(query.candidates.items[0].text, "木");
    assert_eq!(engine.take_raw(), "一丨丿丶");
}

#[test]
fn stroke_wildcard_matches_any_single_stroke_and_does_not_enter_question_mode() {
    let mut engine = stroke_engine();
    engine.set_input("?zhs");
    assert!(!engine.question_mode());
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "？乛一丨");
    assert!(
        query.candidates.items.iter().any(|c| c.text == "中"),
        "?zhs 应命中「中」，实际: {:?}",
        query
            .candidates
            .items
            .iter()
            .take(10)
            .map(|c| &c.text)
            .collect::<Vec<_>>()
    );

    engine.set_input("h?pn");
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "一？丿丶");
    assert!(query.candidates.items.iter().any(|c| c.text == "木"));
}

#[test]
fn stroke_radicals_and_apply_radical() {
    let mut engine = stroke_engine();
    engine.set_input("h");
    let query = engine.query().unwrap();
    assert!(query.pinyin_choices.iter().any(|r| r == "扌"));
    assert!(query.pinyin_choices.iter().any(|r| r == "木"));

    assert!(engine.apply_stroke_radical("木"));
    assert_eq!(engine.composition().text(), "hspn");
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "一丨丿丶");
    assert_eq!(query.candidates.items[0].text, "木");
}

#[test]
fn stroke_separated_multi_char_words_and_partial_commit() {
    let mut engine = stroke_engine();
    // 中 = szhs, 国 = szhhshnh
    engine.set_input("szhs'szh");
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "丨乛一丨'丨乛一");
    assert!(
        query.candidates.items.iter().any(|c| c.text == "中国"),
        "szhs'szh 应命中词组「中国」，实际: {:?}",
        query
            .candidates
            .items
            .iter()
            .take(10)
            .map(|c| &c.text)
            .collect::<Vec<_>>()
    );

    // 选单字「中」应只消费第一段及分隔符，留下第二段 szh（hold_selections 默认开启，先暂存「中」待整段选完一起上屏）
    let zhong = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "中")
        .cloned()
        .expect("首段单字「中」应保留在候选中");
    let committed = engine.commit(&zhong);
    assert_eq!(committed, "");
    assert_eq!(engine.held_text(), "中");
    assert_eq!(engine.composition().text(), "szh");
    let next_query = engine.query().unwrap();
    assert_eq!(next_query.marked_text(), "中丨乛一");
    let guo = next_query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "国")
        .cloned()
        .expect("剩余 szh 应命中「国」");
    assert_eq!(engine.commit(&guo), "中国");
    assert!(engine.composition().is_empty());

    // 选两字词「中国」应整段消费
    engine.set_input("szhs'szh");
    let query = engine.query().unwrap();
    let zg = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "中国")
        .cloned()
        .unwrap();
    assert_eq!(engine.commit(&zg), "中国");
    assert!(engine.composition().is_empty());
}

#[test]
fn stroke_traditional_and_caret_movement() {
    let mut engine = stroke_engine();
    engine.set_traditional(TraditionalVariant::Taiwan);
    engine.set_input("szhs'szh");
    let query = engine.query().unwrap();
    assert!(query.candidates.items.iter().any(|c| c.text == "中國"));

    assert!(engine.move_cursor_to_marked(&query, 4));
    assert_eq!(engine.composition().cursor(), 4);
    let raw = engine.raw_preedit();
    assert_eq!(raw.text, "丨乛一丨'丨乛一");
    assert_eq!(raw.cursor_bytes, "丨乛一丨".len());
}

/// 没有精确与前缀命中时，多敲、漏敲两笔的字也在容错范围里。
#[test]
fn two_extra_strokes_still_find_the_character() {
    let mut engine = stroke_engine();
    engine.set_input("hhspnn");
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert!(texts.iter().any(|text| text == "木"), "{texts:?}");
}
