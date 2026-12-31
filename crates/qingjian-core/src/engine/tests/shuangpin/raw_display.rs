//! 双拼原始按键显示（`shuangpin_raw_preedit` / `shuangpin_raw_window`）与音节分隔符（#1420）。

use qingjian_dictionary::AuxCodeTable;

use super::*;

#[test]
fn shuangpin_shows_raw_keys_in_preedit_and_decoded_pinyin_in_segments() {
    let mut engine = xiaohe();
    engine.set_shuangpin_raw_preedit(true);
    engine.set_input("kdfa");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "开发");
    // 输入框内 marked_text 显示按音节分隔的原始输入按键
    assert_eq!(query.marked_text(), "kd'fa");
    assert_eq!(query.marked_cursor(), 5);
    assert_eq!(query.text, "kdfa");
    // 候选窗口顶部拼音行保持显示解码全拼
    let segments_text: String = query
        .marked_segments()
        .iter()
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(segments_text, "kai'fa");
    assert_eq!(query.segments_cursor(), 6);

    // 移动光标到中间 kd|fa
    engine.move_cursor_left();
    engine.move_cursor_left();
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "kd'fa");
    assert_eq!(query.marked_cursor(), 2);
    let segments_text: String = query
        .marked_segments()
        .iter()
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(segments_text, "kai'fa");
    assert_eq!(query.segments_cursor(), 3);

    // k|dfa：输入框里光标后的键原样，和敲的对得上；候选窗口不看这个开关，与关着时一样按双拼解开
    engine.move_cursor_left();
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "kdfa");
    assert_eq!(query.marked_cursor(), 1);
    let segments_text: String = query
        .marked_segments()
        .iter()
        .map(|s| s.text.as_str())
        .collect();
    assert_eq!(segments_text, "k'den'a");
}

/// 两个开关各管一处：输入框按 `shuangpin_raw_preedit`，候选窗口的拼音行按 `shuangpin_raw_window`。
#[test]
fn shuangpin_window_and_preedit_switch_independently() {
    let window = |query: &Query| {
        let (segments, cursor) = query.window_segments(None);
        let text: String = segments.iter().map(|s| s.text.as_str()).collect();
        (text, cursor)
    };
    let mut engine = xiaohe();
    engine.set_input("kdfa");
    for (raw_preedit, raw_window, marked, line) in [
        (false, false, "kai'fa", ("kai'fa", 6)),
        (true, true, "kd'fa", ("kd'fa", 5)),
        (false, true, "kai'fa", ("kd'fa", 5)),
        (true, false, "kd'fa", ("kai'fa", 6)),
    ] {
        engine.set_shuangpin_raw_preedit(raw_preedit);
        engine.set_shuangpin_raw_window(raw_window);
        let query = engine.query().unwrap();
        assert_eq!(query.marked_text(), marked, "{raw_preedit} {raw_window}");
        assert_eq!(
            window(&query),
            (line.0.to_owned(), line.1),
            "{raw_preedit} {raw_window}"
        );
    }

    // kd|fa：光标前后的键分两段，光标后的那段带前导 `'` 按 Rest 画
    engine.set_shuangpin_raw_window(true);
    engine.move_cursor_left();
    engine.move_cursor_left();
    let query = engine.query().unwrap();
    let (segments, cursor) = query.window_segments(None);
    let kinds: Vec<(&str, MarkedKind)> =
        segments.iter().map(|s| (s.text.as_str(), s.kind)).collect();
    assert_eq!(
        kinds,
        [("kd", MarkedKind::Typed), ("'fa", MarkedKind::Rest)]
    );
    assert_eq!(cursor, 2);

    // 全拼不受影响
    let mut engine = super::super::engine();
    engine.set_shuangpin_raw_window(true);
    engine.set_input("kaifa");
    assert_eq!(window(&engine.query().unwrap()).0, "kai'fa");
}

/// 输入框显示敲的键时，引导键辅码的触发键与码段仍跟在后面，光标落在码段后。
#[test]
fn raw_input_segments_keep_the_aux_code() {
    let codes = AuxCodeTable::from_pairs([("开发".to_owned(), "kf".to_owned())]).unwrap();
    let mut engine = xiaohe().with_aux_codes(vec![Arc::new(codes)]);
    engine.set_aux_enabled(true);
    engine.set_shuangpin_raw_preedit(true);
    engine.set_input("kdfa");
    assert!(engine.aux_trigger(';'));
    engine.enter_aux();
    engine.push_aux_code('k');
    let query = engine.query().unwrap();
    let (segments, cursor) = query.input_segments();
    let text: String = segments.iter().map(|s| s.text.as_str()).collect();
    assert_eq!((text.as_str(), cursor), ("kd'fa;k", 7));
    assert_eq!(
        (query.marked_text().as_str(), query.marked_cursor()),
        ("kd'fa;k", 7)
    );
}

/// 双拼原始按键按音节自动加 `'`（#1420）：单音节、断尾、显式 `'`、光标移动与回车原样上屏。
#[test]
fn shuangpin_raw_display_inserts_syllable_separators() {
    let mut engine = xiaohe();
    engine.set_shuangpin_raw_preedit(true);
    engine.set_shuangpin_raw_window(true);

    for (input, expected, cursor) in [
        ("kd", "kd", 2),
        ("kdf", "kd'f", 4),
        ("kdfa", "kd'fa", 5),
        ("kdfave", "kd'fa've", 8),
        ("kdfl", "kd'fl", 5),
        ("xi'an", "xi'an", 5),
    ] {
        engine.set_input(input);
        let query = engine.query().unwrap();
        assert_eq!(query.marked_text(), expected, "marked_text for {input}");
        assert_eq!(query.marked_cursor(), cursor, "marked_cursor for {input}");
        let (win_segs, win_cursor) = query.window_segments(None);
        let win_text: String = win_segs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(win_text, expected, "window_segments for {input}");
        assert_eq!(win_cursor, cursor, "window_cursor for {input}");
    }

    // 光标在开头 |kdfave、音节边界 kd|fave、音节中间 kdf|ave
    engine.set_input("kdfave");
    engine.move_cursor_home();
    let query = engine.query().unwrap();
    assert_eq!(
        (query.marked_text().as_str(), query.marked_cursor()),
        ("kd'fa've", 0)
    );

    engine.move_cursor_end();
    for _ in 0..4 {
        engine.move_cursor_left();
    }
    let query = engine.query().unwrap();
    assert_eq!(
        (query.marked_text().as_str(), query.marked_cursor()),
        ("kd'fa've", 2)
    );

    engine.move_cursor_right(); // kdf|ave
    let query = engine.query().unwrap();
    assert_eq!(
        (query.marked_text().as_str(), query.marked_cursor()),
        ("kd'fave", 4)
    );

    // 用户显式敲了 `'`：光标停在 `'` 前后都不重复插 `'`
    engine.set_input("xi'an");
    engine.move_cursor_left();
    engine.move_cursor_left(); // xi'|an
    let query = engine.query().unwrap();
    assert_eq!(
        (query.marked_text().as_str(), query.marked_cursor()),
        ("xi'an", 3)
    );
    engine.move_cursor_left(); // xi|'an
    let query = engine.query().unwrap();
    assert_eq!(
        (query.marked_text().as_str(), query.marked_cursor()),
        ("xi'an", 2)
    );

    // 回车原样上屏不含自动插入的 `'`
    engine.set_input("kdfa");
    assert_eq!(engine.take_raw(), "kdfa");
}

/// 中英混输：英文词整个留着，拼音部分按音节分开；用户敲的键一个不多一个不少。
#[test]
fn raw_display_keeps_english_words_whole_in_mixed_input() {
    let dictionary = Dictionary::parse(
        "我的\two de\t90000\n我\two\t90000\n的\tde\t90000\n账号\tzhang hao\t900000\n",
    )
    .unwrap();
    let english = WordList::parse("rust\trust\t4500\nGitHub\tgithub\t4800\n").unwrap();
    let mut engine = Engine::new(dictionary).with_english(english);
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_shuangpin_raw_preedit(true);
    for (input, top, shown) in [
        ("woderust", "我的rust", "wo'de'rust"),
        ("githubvhhc", "GitHub账号", "github'vh'hc"),
    ] {
        engine.set_input(input);
        let query = engine.query().unwrap();
        assert_eq!(query.candidates.items[0].text, top);
        assert_eq!(query.marked_text(), shown);
        assert_eq!(query.marked_cursor(), shown.len());
    }
}

/// 用 `;` 当韵母的方案，`;` 算在音节里；混着打全拼时按读出来的音节分。
#[test]
fn raw_display_follows_the_reading_in_semicolon_and_full_pinyin_schemes() {
    let mut engine = engine();
    engine.set_shuangpin(Some(Scheme::Microsoft));
    engine.set_shuangpin_raw_preedit(true);
    engine.set_input("x;x;");
    assert_eq!(engine.query().unwrap().marked_text(), "x;'x;");

    let dictionary = Dictionary::parse("北京\tbei jing\t900000\n").unwrap();
    let mut engine = Engine::new(dictionary);
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_shuangpin_full_pinyin(true);
    engine.set_shuangpin_raw_preedit(true);
    engine.set_input("beijing");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "北京");
    assert_eq!(query.marked_text(), "bei'jing");
}

/// 光标挪到每个位置，显示串去掉 `'` 都还是敲的键，光标前的字母数也对得上。
#[test]
fn raw_display_never_changes_the_typed_keys() {
    let mut engine = xiaohe();
    engine.set_shuangpin_raw_preedit(true);
    for input in ["kdfave", "kdfl", "nihcm", "kdaf", "hello"] {
        engine.set_input(input);
        for left in 0..=input.len() {
            engine.move_cursor_end();
            for _ in 0..left {
                engine.move_cursor_left();
            }
            let Ok(query) = engine.query() else { continue };
            let shown = query.marked_text();
            assert_eq!(shown.replace('\'', ""), input, "{input} 左移 {left}");
            assert!(!shown.contains("''"), "{shown}");
            let before: String = shown.chars().take(query.marked_cursor()).collect();
            assert_eq!(
                before.replace('\'', "").len(),
                input.len() - left,
                "{input} 左移 {left}：{shown}"
            );
        }
    }
}

/// 首选就是在打的英文词时整个显示，双拼读得通的照样按音节分。
#[test]
fn raw_display_shows_an_english_word_whole_when_it_leads() {
    let dictionary = Dictionary::parse("开发\tkai fa\t90000\n").unwrap();
    let english = WordList::parse("hello\thello\t6000\n").unwrap();
    let mut engine = Engine::new(dictionary).with_english(english);
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_shuangpin_raw_preedit(true);
    engine.set_shuangpin_raw_window(true);
    engine.set_input("hello");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "hello");
    assert_eq!(
        (query.marked_text(), query.marked_cursor()),
        ("hello".to_owned(), 5)
    );
    assert_eq!(query.window_segments(None).0[0].text, "hello");

    engine.set_input("kdfa");
    assert_eq!(engine.query().unwrap().marked_text(), "kd'fa");
}

/// 只开「输入框显示按键」时，候选窗口的拼音行不管光标在哪都与两个开关全关时一样，不混进敲的键。
#[test]
fn window_line_ignores_the_input_box_switch_at_every_cursor() {
    let lines = |raw_preedit: bool| -> Vec<(String, usize)> {
        let mut engine = xiaohe();
        engine.set_shuangpin_raw_preedit(raw_preedit);
        engine.set_input("kdfave");
        (0..=6)
            .map(|_| {
                let (segments, cursor) = engine.query().unwrap().window_segments(None);
                engine.move_cursor_left();
                (segments.iter().map(|s| s.text.as_str()).collect(), cursor)
            })
            .collect()
    };
    let shown = lines(true);
    assert_eq!(shown, lines(false));
    assert_eq!(shown[4], ("kai'fa'zhe".to_owned(), 3));
}
