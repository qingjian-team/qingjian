use super::*;
use crate::SyllablePattern;

const SAMPLE: &str = "# 测试词库\n开发\tkai fa\t9000\n开发者\tkai fa zhe\t3000\n开饭\tkai fan\t800\n开放\tkai fang\t2000\n咖啡\tka fei\t5000\n开\tkai\t20000\n";

fn texts<'a>(matches: &'a [Match<'a>]) -> Vec<&'a str> {
    matches.iter().map(|m| m.text).collect()
}

#[test]
fn full_syllables_match_exact_and_longer_words() {
    let dictionary = Dictionary::parse(SAMPLE).unwrap();
    let matches = dictionary.lookup(&["kai", "fa"], false);
    assert_eq!(texts(&matches), ["开发", "开发者"]);
    assert!(matches[0].exact);
    assert!(!matches[1].exact);
    assert_eq!(matches[0].pinyin, "kai fa");
}

#[test]
fn exact_lookup_only_returns_words_of_the_same_length() {
    let dictionary = Dictionary::parse(SAMPLE).unwrap();
    let exact = dictionary.lookup_exact(&[
        SyllablePattern::complete("kai"),
        SyllablePattern::complete("fa"),
    ]);
    assert_eq!(texts(&exact), ["开发"]);
    let partial = dictionary.lookup_exact(&[
        SyllablePattern::complete("kai"),
        SyllablePattern::prefix("f"),
    ]);
    assert_eq!(texts(&partial), ["开发", "开饭", "开放"]);
    let single = dictionary.lookup_exact(&[SyllablePattern::complete("kai")]);
    assert_eq!(texts(&single), ["开"]);
    assert!(
        dictionary
            .lookup_exact(&[SyllablePattern::complete("ka")])
            .is_empty()
    );
    assert_eq!(
        dictionary.total_frequency(),
        9000 + 3000 + 800 + 2000 + 5000 + 20000
    );
}

#[test]
fn partial_last_syllable_matches_by_prefix() {
    let dictionary = Dictionary::parse(SAMPLE).unwrap();
    let matches = dictionary.lookup(&["kai", "fa"], true);
    assert_eq!(texts(&matches), ["开发", "开发者", "开饭", "开放"]);
}

#[test]
fn single_complete_syllable_does_not_match_longer_syllables() {
    let dictionary = Dictionary::parse(SAMPLE).unwrap();
    let matches = dictionary.lookup(&["ka"], false);
    assert_eq!(texts(&matches), ["咖啡"]);
    assert!(!matches[0].exact);
}

#[test]
fn initials_pattern_matches_abbreviations() {
    let dictionary = Dictionary::parse(SAMPLE).unwrap();
    let matches =
        dictionary.lookup_pattern(&[SyllablePattern::prefix("k"), SyllablePattern::prefix("f")]);
    let mut found = texts(&matches);
    found.sort_unstable();
    assert_eq!(found, ["咖啡", "开发", "开发者", "开放", "开饭"]);
    let mixed = dictionary.lookup_pattern(&[
        SyllablePattern::complete("kai"),
        SyllablePattern::prefix("f"),
    ]);
    assert!(!texts(&mixed).contains(&"咖啡"));
}

#[test]
fn homophones_are_sorted_by_frequency() {
    let dictionary = Dictionary::parse("发\tfa\t100\n法\tfa\t300\n乏\tfa\t50\n").unwrap();
    assert_eq!(
        texts(&dictionary.lookup(&["fa"], false)),
        ["法", "发", "乏"]
    );
    assert_eq!(dictionary.len(), 3);
}

#[test]
fn normalizes_u_umlaut_keys_and_queries() {
    let dictionary = Dictionary::parse("略\tlue\t100\n虐\tnve\t90\n").unwrap();
    assert_eq!(dictionary.entries().next().unwrap().pinyin, "lve");
    assert_eq!(texts(&dictionary.lookup(&["lue"], false)), ["略"]);
    assert_eq!(texts(&dictionary.lookup(&["lve"], false)), ["略"]);
    assert_eq!(texts(&dictionary.lookup(&["nue"], false)), ["虐"]);
    assert_eq!(texts(&dictionary.lookup(&["nve"], false)), ["虐"]);
}

#[test]
fn rejects_malformed_line() {
    let error = Dictionary::parse("开发\tkai fa\tabc\n").unwrap_err();
    assert!(matches!(error, DictionaryError::Line { line: 1, .. }));
}

/// 与线性扫描版对拍：随机词库、随机模式（含每个位置多种写法），结果集必须完全一致（顺序按键排序后比较）。
#[test]
fn narrowing_agrees_with_linear_scan() {
    const SYLLABLES: [&str; 14] = [
        "a", "an", "ang", "ka", "kai", "kan", "kang", "fa", "fan", "fang", "fei", "shi", "sha",
        "shang",
    ];
    // 简单的线性同余随机数，测试可复现
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    let mut next = move |bound: usize| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((state >> 33) as usize) % bound
    };
    let mut tsv = String::new();
    for i in 0..3000 {
        let count = 1 + next(4);
        let key: Vec<&str> = (0..count)
            .map(|_| SYLLABLES[next(SYLLABLES.len())])
            .collect();
        tsv.push_str(&format!("词{i}\t{}\t{}\n", key.join(" "), 1 + next(1000)));
    }
    let dictionary = Dictionary::parse(&tsv).unwrap();
    let random_pattern = |next: &mut dyn FnMut(usize) -> usize| {
        let syllable = SYLLABLES[next(SYLLABLES.len())];
        if next(2) == 0 {
            SyllablePattern::complete(syllable)
        } else {
            SyllablePattern::prefix(&syllable[..1 + next(syllable.len())])
        }
    };
    let by_key = |a: &Match<'_>, b: &Match<'_>| (a.pinyin, a.text).cmp(&(b.pinyin, b.text));
    let mut cases = 0;
    for round in 0..600 {
        let count = 1 + next(4);
        let positions: Vec<Vec<SyllablePattern<'_>>> = (0..count)
            .map(|_| {
                let alternatives = if round < 300 { 1 } else { 1 + next(3) };
                let mut position: Vec<SyllablePattern<'_>> = Vec::new();
                for _ in 0..alternatives {
                    let candidate = random_pattern(&mut next);
                    // 契约：同一位置的写法不能互相覆盖
                    let overlaps = position.iter().any(|p| {
                        (!p.complete && candidate.text.starts_with(p.text))
                            || (!candidate.complete && p.text.starts_with(candidate.text))
                            || p.text == candidate.text
                    });
                    if !overlaps {
                        position.push(candidate);
                    }
                }
                position
            })
            .collect();
        let mut slow = dictionary.lookup_scan(&positions);
        slow.sort_by(by_key);
        let mut fast = if round < 300 {
            let single: Vec<SyllablePattern<'_>> = positions.iter().map(|p| p[0]).collect();
            dictionary.lookup_pattern(&single)
        } else {
            dictionary.lookup_pattern_alt(&positions)
        };
        fast.sort_by(by_key);
        assert_eq!(fast, slow, "positions {positions:?}");
        let mut exact = if round < 300 {
            let single: Vec<SyllablePattern<'_>> = positions.iter().map(|p| p[0]).collect();
            dictionary.lookup_exact(&single)
        } else {
            dictionary.lookup_exact_alt(&positions)
        };
        exact.sort_by(by_key);
        let (mut stepped, has_longer) = dictionary.lookup_exact_alt_step(&positions);
        stepped.sort_by(by_key);
        let expected_longer = slow.iter().any(|m| !m.exact);
        slow.retain(|m| m.exact);
        assert_eq!(exact, slow, "exact positions {positions:?}");
        assert_eq!(stepped, slow, "stepped positions {positions:?}");
        assert_eq!(has_longer, expected_longer, "has_longer {positions:?}");
        cases += usize::from(!fast.is_empty());
    }
    assert!(cases > 200, "too few non-empty cases: {cases}");
}

#[test]
fn qj_round_trip_preserves_every_lookup() {
    let dictionary = Dictionary::parse(SAMPLE).unwrap();
    let dir = std::env::temp_dir().join("qingjian-dictionary-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("dict-{}.qj", std::process::id()));
    let metadata = Metadata {
        name: "测试词库".to_owned(),
        license: "MIT".to_owned(),
        ..Metadata::default()
    };
    dictionary.write_qj(&path, &metadata).unwrap();
    let mapped = Dictionary::from_path(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(&mapped.texts, Text::Mapped { .. }));
    assert!(matches!(&mapped.keys, Text::Mapped { .. }));
    assert!(matches!(&mapped.index, Table::Mapped { .. }));
    assert!(matches!(&mapped.slots, Table::Mapped { .. }));
    assert_eq!(mapped.len(), dictionary.len());
    assert_eq!(mapped.total_frequency(), dictionary.total_frequency());
    assert_eq!(mapped.metadata().unwrap().name, "测试词库");
    assert_eq!(mapped.metadata().unwrap().entries, dictionary.len() as u64);
    for (syllables, partial) in [
        (vec!["kai", "fa"], false),
        (vec!["kai"], true),
        (vec!["k", "f"], true),
        (vec!["ka"], true),
    ] {
        let original = dictionary.lookup(&syllables, partial);
        let reopened = mapped.lookup(&syllables, partial);
        assert_eq!(texts(&reopened), texts(&original), "{syllables:?}");
    }
}

#[test]
fn legacy_qj_umlaut_keys_remain_queryable() {
    let legacy = Dictionary {
        texts: Text::Owned("略虐".to_owned()),
        keys: Text::Owned("luenue".to_owned()),
        index: Table::Owned(vec![
            KeyIndex {
                key_start: 0,
                first_slot: 0,
                slot_count: 1,
                key_len: 3,
                reserved: 0,
            },
            KeyIndex {
                key_start: 3,
                first_slot: 1,
                slot_count: 1,
                key_len: 3,
                reserved: 0,
            },
        ]),
        slots: Table::Owned(vec![
            Slot {
                text_start: 0,
                frequency: 100,
                text_len: 3,
                tones: 0,
            },
            Slot {
                text_start: 3,
                frequency: 90,
                text_len: 3,
                tones: 0,
            },
        ]),
        spills: Table::default(),
        spilled: Text::default(),
        total_frequency: 190,
        metadata: None,
        secondary: false,
        chars_only: false,
        readings: Default::default(),
        prefix_buckets: Default::default(),
        candidate_index: None,
    };
    let dir = std::env::temp_dir().join("qingjian-dictionary-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("legacy-dict-{}.qj", std::process::id()));
    let metadata = Metadata {
        name: "旧词库".to_owned(),
        ..Metadata::default()
    };
    legacy.write_qj(&path, &metadata).unwrap();

    let dictionary = Dictionary::open_qj(&path).unwrap();
    std::fs::remove_file(&path).unwrap();

    assert!(matches!(&dictionary.texts, Text::Owned(_)));
    assert!(matches!(&dictionary.keys, Text::Owned(_)));
    assert!(matches!(&dictionary.index, Table::Owned(_)));
    assert!(matches!(&dictionary.slots, Table::Owned(_)));
    assert_eq!(dictionary.metadata().unwrap().name, "旧词库");
    assert_eq!(texts(&dictionary.lookup(&["lue"], false)), ["略"]);
    assert_eq!(texts(&dictionary.lookup(&["lve"], false)), ["略"]);
    assert_eq!(texts(&dictionary.lookup(&["nue"], false)), ["虐"]);
    assert_eq!(texts(&dictionary.lookup(&["nve"], false)), ["虐"]);
}

#[test]
fn toned_and_toneless_pinyin_share_keys() {
    let dictionary =
        Dictionary::parse("你好\tni3 hao3\t100\n拟好\tni hao\t10\n东西\tdong1 xi5\t50\n").unwrap();
    let matches = dictionary.lookup(&["ni", "hao"], false);
    assert_eq!(texts(&matches), ["你好", "拟好"]);
    assert_eq!(matches[0].pinyin, "ni hao");
    assert_eq!(matches[0].tones.to_vec(2), [3, 3]);
    assert_eq!(matches[1].tones.to_vec(2), [0, 0]);
    assert_eq!(
        dictionary.lookup(&["dong", "xi"], false)[0].tones.to_vec(2),
        [1, 5]
    );
}

#[test]
fn tones_survive_qj_round_trip() {
    let source = "你好\tni3 hao3\t100\n\
                  中华人民共和国\tzhong1 hua2 ren2 min2 gong4 he2 guo2\t80\n\
                  一二三四五六\tyi1 er4 san1 si4 wu3 liu4\t5\n\
                  一二三四五六\tyi er san si wu liu\t3\n\
                  绿\tlv4\t9\n";
    let original = Dictionary::parse(source).unwrap();
    let dir = std::env::temp_dir().join("qingjian-dictionary-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("toned-dict-{}.qj", std::process::id()));
    original.write_qj(&path, &Metadata::default()).unwrap();
    let reopened = Dictionary::open_qj(&path).unwrap();
    std::fs::remove_file(&path).unwrap();

    let tones_of = |dictionary: &Dictionary| {
        dictionary
            .entries()
            .map(|m| (m.text.to_owned(), m.tones.to_vec(m.syllable_count())))
            .collect::<Vec<_>>()
    };
    assert_eq!(tones_of(&reopened), tones_of(&original));
    let long = reopened.lookup(&["zhong", "hua", "ren", "min", "gong", "he", "guo"], false);
    assert_eq!(long[0].tones.to_vec(7), [1, 2, 2, 2, 4, 2, 2]);
    let six = reopened.lookup(&["yi", "er", "san", "si", "wu", "liu"], false);
    assert_eq!(six[0].tones.to_vec(6), [1, 4, 1, 4, 3, 4]);
    assert_eq!(six[1].tones.to_vec(6), [0; 6]);
    assert_eq!(reopened.lookup(&["lv"], false)[0].tones.get(0), 4);
}

#[test]
fn reading_share_splits_a_polyphone_by_reading_frequency() {
    let dictionary =
        Dictionary::parse("区\tqu\t90\n区\tou\t9\n偶\tou\t5\n区别\tqu bie\t50\n").unwrap();
    let ou = dictionary.lookup(&["ou"], false);
    let share = |text: &str| ou.iter().find(|m| m.text == text).unwrap().reading_share();
    assert!((share("区") - 10.0 / 100.0).abs() < 1e-9);
    assert_eq!(share("偶"), 1.0);
    // 多音节的词不查表
    let bie = dictionary.lookup(&["qu", "bie"], false);
    assert_eq!(bie[0].reading_share(), 1.0);
}

/// 写库时把总词频与多音字读音和放进 `STAT`、给头打「键已规范化」标志；读回来不用再扫全库，值仍一致。
#[test]
fn stats_and_flag_are_written_and_read_back() {
    let source = "区\tqu\t90\n区\tou\t9\n偶\tou\t5\n区别\tqu bie\t50\n";
    let dictionary = Dictionary::parse(source).unwrap();
    let dir = std::env::temp_dir().join("qingjian-dictionary-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("stats-{}.qj", std::process::id()));
    dictionary.write_qj(&path, &Metadata::default()).unwrap();

    let container = Container::open(&path, Kind::Dictionary).unwrap();
    assert_eq!(container.flags() & FLAG_KEYS_CANONICAL, FLAG_KEYS_CANONICAL);
    assert!(container.bytes(STAT_TAG).is_ok());

    let mapped = Dictionary::open_qj(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(mapped.total_frequency(), 90 + 9 + 5 + 50);
    assert_eq!(mapped.readings.total("区"), 99);
    assert_eq!(mapped.readings.total("偶"), 0);
}

/// 0.4.0 及更早写出的文件没有 `STAT`、头里也没有标志：仍按老办法扫全库，结果一样。
#[test]
fn file_without_stats_or_flag_still_loads() {
    let dictionary =
        Dictionary::parse("区\tqu\t90\n区\tou\t9\n偶\tou\t5\n区别\tqu bie\t50\n").unwrap();
    let dir = std::env::temp_dir().join("qingjian-dictionary-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("old-{}.qj", std::process::id()));
    Writer::new(Kind::Dictionary, &Metadata::default())
        .unwrap()
        .section(TEXT_TAG, dictionary.texts.as_bytes())
        .section(KEYS_TAG, dictionary.keys.as_bytes())
        .section(INDEX_TAG, dictionary.index.as_bytes())
        .section(SLOTS_TAG, dictionary.slots.as_bytes())
        .write_to(&path)
        .unwrap();

    let container = Container::open(&path, Kind::Dictionary).unwrap();
    assert_eq!(container.flags(), 0);
    assert!(container.bytes(STAT_TAG).is_err());

    let mapped = Dictionary::open_qj(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(mapped.total_frequency(), 90 + 9 + 5 + 50);
    assert_eq!(mapped.readings.total("区"), 99);
    assert_eq!(texts(&mapped.lookup(&["ou"], false)), ["区", "偶"]);
}

/// 导出的 TSV 再读回来是同一本：词、拼音、词频与已知的声调都在，元数据写成开头的注释。
#[test]
fn exported_tsv_reads_back_as_the_same_dictionary() {
    let source = "你好\tni3 hao3\t900\n行\txing2\t50\n行\thang\t30\n绿色\tlv4 se4\t70\n";
    let dictionary = Dictionary::parse(source).unwrap();
    let dir = std::env::temp_dir().join("qingjian-dictionary-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("export-{}.qj", std::process::id()));
    let metadata = Metadata {
        name: "测试词库".to_owned(),
        license: "CC-BY-SA-4.0".to_owned(),
        attribution: "青简".to_owned(),
        ..Metadata::default()
    };
    dictionary.write_qj(&path, &metadata).unwrap();
    let packed = Dictionary::from_path(&path).unwrap();
    std::fs::remove_file(&path).unwrap();

    let mut out = Vec::new();
    assert_eq!(packed.write_tsv(&mut out).unwrap(), 4);
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("# name: 测试词库\n# license: CC-BY-SA-4.0\n# attribution: 青简\n"));
    assert!(text.contains("你好\tni3 hao3\t900\n"));
    assert!(text.contains("行\thang\t30\n"));

    let reread = Dictionary::parse(&text).unwrap();
    let rows = |d: &Dictionary| {
        let mut rows: Vec<(String, String, u32, Vec<u8>)> = d
            .entries()
            .map(|m| {
                let syllables = m.pinyin.split(' ').count();
                (
                    m.text.to_owned(),
                    m.pinyin.to_owned(),
                    m.frequency,
                    m.tones.to_vec(syllables),
                )
            })
            .collect();
        rows.sort();
        rows
    };
    assert_eq!(rows(&reread), rows(&dictionary));
}

#[test]
fn chars_only_skips_multi_syllable_keys() {
    let mut dictionary = Dictionary::parse(SAMPLE).unwrap();
    dictionary.set_chars_only(true);
    assert!(dictionary.lookup(&["kai", "fa"], false).is_empty());
    assert_eq!(texts(&dictionary.lookup(&["kai"], false)), ["开"]);
    // 反查用的全部词目不受影响
    assert_eq!(dictionary.entries().count(), 6);
}

#[test]
fn capped_lookup_keeps_all_exact_words_and_top_frequency_longer_words() {
    // 超过 LINEAR_SCAN_LIMIT 才会走有界取词分支；填一批低频长词，保留目标词做断言。
    let mut source = String::from(
        "开\tkai\t20000\n开发\tkai fa\t9000\n咖啡\tka fei\t5000\n开发者\tkai fa zhe\t3000\n开放\tkai fang\t2000\n开饭\tkai fan\t800\n",
    );
    for i in 0..35_000 {
        let code = format!(
            "k {}{}{}{}",
            (b'a' + (i % 26) as u8) as char,
            (b'a' + ((i / 26) % 26) as u8) as char,
            (b'a' + ((i / 676) % 26) as u8) as char,
            (b'a' + ((i / 17_576) % 26) as u8) as char
        );
        source.push_str(&format!("填{i}\t{code}\t1\n"));
    }
    for i in 0..35_000 {
        let code = format!(
            "kai {}{}{}{}",
            (b'a' + (i % 26) as u8) as char,
            (b'a' + ((i / 26) % 26) as u8) as char,
            (b'a' + ((i / 676) % 26) as u8) as char,
            (b'a' + ((i / 17_576) % 26) as u8) as char
        );
        source.push_str(&format!("长{i}\t{code}\t1\n"));
    }
    let mut dictionary = Dictionary::parse(&source).unwrap();
    dictionary.candidate_index = Some(CandidateIndex::build(&dictionary));

    // 未打完的音节：精确词（开）全留，更长的词只按词频取前 cap 条。
    let partial = dictionary.lookup_pattern_alt_capped(&[vec![SyllablePattern::prefix("k")]], 2);
    let mut partial_texts = texts(&partial);
    partial_texts.sort_unstable();
    assert_eq!(partial_texts, ["咖啡", "开", "开发"]);
    assert!(partial.iter().any(|m| m.text == "开" && m.exact));
    assert!(partial.iter().filter(|m| m.text != "开").all(|m| !m.exact));
    // cap 为 0：只要精确词（调用方已攒够整词候选，不再需要更长词）。
    let exact = dictionary.lookup_pattern_alt_capped(&[vec![SyllablePattern::prefix("k")]], 0);
    assert_eq!(texts(&exact), ["开"]);
    // 完整音节：精确词（开）之后，更长词同样只取词频最高的 cap 条。
    let complete =
        dictionary.lookup_pattern_alt_capped(&[vec![SyllablePattern::complete("kai")]], 2);
    let mut complete_texts = texts(&complete);
    complete_texts.sort_unstable();
    assert_eq!(complete_texts, ["开", "开发", "开发者"]);
    // 流式回调与收集版一致。
    let mut streamed = Vec::new();
    dictionary.visit_pattern_alt_capped(&[vec![SyllablePattern::prefix("k")]], 2, |hit| {
        streamed.push(hit)
    });
    let mut streamed_texts = texts(&streamed);
    streamed_texts.sort_unstable();
    assert_eq!(streamed_texts, partial_texts);
    // 小 cap 不小到能截断时，结果与无界查询完全一致（只是顺序不同）。
    let mut all = dictionary.lookup_pattern_alt(&[vec![SyllablePattern::prefix("k")]]);
    let mut capped = dictionary
        .lookup_pattern_alt_capped(&[vec![SyllablePattern::prefix("k")]], dictionary.len());
    all.sort_by_key(|m| m.text);
    capped.sort_by_key(|m| m.text);
    assert_eq!(capped, all);
}
