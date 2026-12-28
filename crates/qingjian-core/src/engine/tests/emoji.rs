//! emoji。

use super::*;

#[test]
fn emoji_limit_preserves_words_and_can_be_disabled_and_restored() {
    let table = EmojiTable::parse("开发\t👨‍💻 🛠️ 🧑‍💻\n开\t🔓\n").unwrap();
    let mut engine = engine().with_emoji(table);
    engine.set_input("kaifazhe");
    let original = engine.query().unwrap().candidates.items;
    let words: Vec<_> = original
        .iter()
        .filter(|c| c.kind != CandidateKind::Emoji)
        .map(|c| c.text.clone())
        .collect();
    for limit in [0, 1, 2, 3, usize::MAX, 0, 3] {
        engine.set_emoji_limit(limit);
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(
            items
                .iter()
                .filter(|c| c.kind == CandidateKind::Emoji)
                .count(),
            limit.min(3)
        );
        assert_eq!(
            items
                .iter()
                .filter(|c| c.kind != CandidateKind::Emoji)
                .map(|c| c.text.clone())
                .collect::<Vec<_>>(),
            words
        );
        assert_eq!(engine.composition().text(), "kaifazhe");
    }
}

#[test]
fn emoji_limit_applies_in_english_mode_and_keeps_commit_behavior() {
    let words = WordList::parse("smile\nsmiled\n").unwrap();
    let table = EmojiTable::parse("smile\t😀 😄\n").unwrap();
    let mut engine = engine().with_english(words).with_emoji(table);
    engine.set_english_mode(true);
    engine.set_input("smile");
    engine.set_emoji_limit(0);
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|c| c.kind != CandidateKind::Emoji)
    );
    engine.set_emoji_limit(1);
    let items = engine.query().unwrap().candidates.items;
    let emojis: Vec<_> = items
        .iter()
        .filter(|c| c.kind == CandidateKind::Emoji)
        .collect();
    assert_eq!(emojis.len(), 1);
    assert_eq!(engine.commit(emojis[0]), "😀");
    assert!(engine.composition().is_empty());
}

#[test]
fn english_words_bring_their_emoji_and_the_emoji_consumes_the_whole_input() {
    let words = WordList::parse("smile\nsmiled\n").unwrap();
    let table = EmojiTable::parse("smile\t😀 😄\n笑\t😄\n").unwrap();
    let mut engine = engine().with_english(words).with_emoji(table);
    engine.set_input("smile");
    let items = engine.query().unwrap().candidates.items;
    let position = items
        .iter()
        .position(|c| c.kind == CandidateKind::English && c.text == "smile")
        .unwrap();
    let emoji = items[position + 1].clone();
    assert_eq!(emoji.kind, CandidateKind::Emoji);
    assert_eq!(emoji.text, "😀");
    assert_eq!(emoji.reading.as_deref(), Some("smile"));
    assert_eq!(engine.commit(&emoji), "😀");
    assert!(engine.composition().is_empty());
}

#[test]
fn emoji_follow_their_word_and_consume_its_syllables() {
    let table = EmojiTable::parse("开发\t👨‍💻 🛠️ 🧑‍💻\n开\t🔓\n").unwrap();
    let mut engine = engine().with_emoji(table);
    engine.set_input("kaifazhe");
    let query = engine.query().unwrap();
    let items = &query.candidates.items;
    let kaifa = items.iter().position(|c| c.text == "开发").unwrap();
    assert_eq!(items[kaifa + 1].text, "👨‍💻");
    assert_eq!(items[kaifa + 1].kind, CandidateKind::Emoji);
    assert_eq!(items[kaifa + 1].reading.as_deref(), Some("开发"));
    assert_eq!(items[kaifa + 2].text, "🛠️");
    // 每个词最多两个，一次最多三个
    assert_eq!(
        items
            .iter()
            .filter(|c| c.kind == CandidateKind::Emoji)
            .count(),
        3
    );
    let emoji = items[kaifa + 1].clone();
    assert_eq!(engine.commit(&emoji), "");
    assert_eq!(engine.held_text(), "👨‍💻");
    assert_eq!(engine.composition().text(), "zhe");
}

#[test]
fn kaomoji_and_symbols_follow_the_emoji_of_their_word_with_their_own_limits() {
    let dictionary = Dictionary::parse("约等于\tyue deng yu\t100\n哭\tku\t100\n").unwrap();
    let table = EmojiTable::parse("约等于\t≈\n").unwrap();
    let mut engine = Engine::new(dictionary).with_emoji(table);
    // CLDR 表里的普通符号筛掉，改由符号表出
    engine.set_input("yuedengyu");
    let items = engine.query().unwrap().candidates.items;
    let position = items.iter().position(|c| c.text == "约等于").unwrap();
    assert_eq!(items[position + 1].text, "≈");
    assert_eq!(items[position + 1].kind, CandidateKind::Symbol);
    assert!(items.iter().all(|c| c.kind != CandidateKind::Emoji));
    engine.set_symbol_limit(0);
    let items = engine.query().unwrap().candidates.items;
    assert!(items.iter().all(|c| !c.kind.follows_word()));

    engine.set_input("ku");
    let items = engine.query().unwrap().candidates.items;
    let ku = items.iter().position(|c| c.text == "哭").unwrap();
    let kaomoji = items[ku + 1..]
        .iter()
        .find(|c| c.kind == CandidateKind::Kaomoji)
        .unwrap();
    assert_eq!(kaomoji.text, "(T_T)");
    assert_eq!(kaomoji.reading.as_deref(), Some("哭"));
    let kaomoji = kaomoji.clone();
    engine.set_kaomoji_limit(0);
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|c| c.kind != CandidateKind::Kaomoji)
    );
    assert_eq!(engine.commit(&kaomoji), "(T_T)");
    assert!(engine.composition().is_empty());
}

#[test]
fn symbol_names_missing_from_the_dictionary_still_bring_their_symbols() {
    let mut engine = engine().with_emoji(EmojiTable::default());
    engine.set_input("jiankuohao");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "尖括号");
    assert_eq!(items[1].text, "〈〉");
    assert_eq!(items[1].kind, CandidateKind::Symbol);
}

#[test]
fn circled_numbers_follow_their_spelled_out_names() {
    let mut engine = engine().with_emoji(EmojiTable::default());
    for (input, name, symbol) in [
        ("yuanquanyi", "圆圈一", "①"),
        ("yuanquanshiwu", "圆圈十五", "⑮"),
        ("yuanquanershi", "圆圈二十", "⑳"),
    ] {
        engine.set_input(input);
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(items[0].text, name);
        assert_eq!(items[1].text, symbol);
    }
}

#[test]
fn a_greek_capital_comes_along_with_its_small_letter() {
    let words = WordList::parse("delta\tdelta\t2970\nalpha\talpha\t2970\n").unwrap();
    let mut engine = engine()
        .with_english(words)
        .with_emoji(EmojiTable::default());
    for (limit, expected) in [(1, vec!["δ", "Δ"]), (0, vec![])] {
        engine.set_symbol_limit(limit);
        engine.set_input("delta");
        let items = engine.query().unwrap().candidates.items;
        let symbols: Vec<_> = items
            .iter()
            .filter(|c| c.kind == CandidateKind::Symbol)
            .map(|c| c.text.as_str())
            .collect();
        assert_eq!(symbols, expected);
    }
}

#[test]
fn comparison_and_punctuation_names_bring_their_symbols() {
    let dictionary = Dictionary::parse(
        "大于\tda yu\t300\n小于\txiao yu\t300\n等于\tdeng yu\t300\n问号\twen hao\t300\n",
    )
    .unwrap();
    let mut engine = Engine::new(dictionary).with_emoji(EmojiTable::default());
    for (input, name, symbol) in [
        ("dayu", "大于", ">"),
        ("xiaoyu", "小于", "<"),
        ("dengyu", "等于", "="),
        ("wenhao", "问号", "？"),
        ("xuhaosan", "序号三", "③"),
        ("xiabiaoer", "下标二", "₂"),
    ] {
        engine.set_input(input);
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(items[0].text, name);
        assert_eq!(items[1].text, symbol);
    }
}

/// 数字单字的 ① 占第一页最后一位，不挤前面的同音字（#1342）；没打完的音节、多音节与关掉符号时不出。
#[test]
fn circled_numbers_take_the_last_place_of_the_first_page() {
    let homophones = "一以已亦易伊依咦意医";
    let lines: String = homophones
        .chars()
        .enumerate()
        .map(|(at, ch)| format!("{ch}\tyi\t{}\n", 1000 - at))
        .collect();
    let dictionary = Dictionary::parse(&format!("{lines}一个\tyi ge\t900\n")).unwrap();
    let mut engine = Engine::new(dictionary).with_emoji(EmojiTable::default());
    let circled = |engine: &mut Engine, input: &str| {
        engine.set_input(input);
        let items = engine.query().unwrap().candidates.items;
        items.iter().position(|c| c.text == "①")
    };
    assert_eq!(circled(&mut engine, "yi"), Some(8));
    assert_eq!(circled(&mut engine, "y"), None);
    assert_eq!(circled(&mut engine, "yige"), None);

    engine.set_input("yi");
    let items = engine.query().unwrap().candidates.items;
    let first_ten: String = items[..10].iter().map(|c| c.text.as_str()).collect();
    assert_eq!(first_ten, "一以已亦易伊依咦①意");
    assert_eq!(engine.commit(&items[8]), "①");
    assert!(engine.composition().is_empty());

    engine.set_symbol_limit(0);
    assert_eq!(circled(&mut engine, "yi"), None);
}

#[test]
fn the_degree_sign_follows_its_single_character() {
    let dictionary = Dictionary::parse("都\tdu\t200\n度\tdu\t100\n").unwrap();
    let mut engine = Engine::new(dictionary).with_emoji(EmojiTable::default());
    engine.set_input("du");
    let items = engine.query().unwrap().candidates.items;
    let du = items.iter().position(|c| c.text == "度").unwrap();
    assert_eq!(items[du + 1].text, "°");
    assert_eq!(items[du + 1].kind, CandidateKind::Symbol);
}

#[test]
fn greek_letter_names_that_are_not_pinyin_still_bring_their_symbols() {
    let words = WordList::parse("iota\tiota\t2970\nupsilon\tupsilon\t2050\n").unwrap();
    let mut engine = engine()
        .with_english(words)
        .with_emoji(EmojiTable::default());
    for (input, symbol) in [("iota", "ι"), ("upsilon", "υ")] {
        engine.set_input(input);
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(items[0].text, input);
        assert_eq!(items[0].kind, CandidateKind::English);
        assert_eq!(items[1].text, symbol);
        assert_eq!(items[1].kind, CandidateKind::Symbol);
    }
}
