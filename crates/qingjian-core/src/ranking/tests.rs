//! 词级排序：结构项、上下文得分、去重，以及前缀词与单字的先后。

use super::*;
use qingjian_dictionary::Match;

fn hit<'a>(text: &'a str, pinyin: &'a str, frequency: u32, exact: bool) -> Match<'a> {
    Match {
        text,
        pinyin,
        frequency,
        reading_total: 0,
        tones: Default::default(),
        secondary: false,
        exact,
    }
}

#[test]
fn exact_beats_frequency_and_weight_beats_static_frequency() {
    let mut items = vec![
        Scored {
            hit: hit("开发者", "kai fa zhe", 99999, false),
            full_last: true,
            coverage: 5,
            abbreviated: 0,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
        Scored {
            hit: hit("开放", "kai fang", 20000, true),
            full_last: false,
            coverage: 5,
            abbreviated: 0,
            weight: 5,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
        Scored {
            hit: hit("开发", "kai fa", 9000, true),
            full_last: true,
            coverage: 5,
            abbreviated: 0,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
    ];
    rank(&mut items, usize::MAX, |_| (0, 0.0));
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts, ["开发", "开放", "开发者"]);
}

#[test]
fn context_score_orders_within_the_same_structure() {
    let mut items = vec![
        Scored {
            hit: hit("把", "ba", 3_000_000, true),
            full_last: true,
            coverage: 2,
            abbreviated: 0,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
        Scored {
            hit: hit("吧", "ba", 2_000_000, true),
            full_last: true,
            coverage: 2,
            abbreviated: 0,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
    ];
    // 上下文说 吧 更像：词频高的 把 让位
    let by_context = |s: &Scored<'_>| (0, if s.hit.text == "吧" { -1.0 } else { -6.0 });
    rank(&mut items, usize::MAX, by_context);
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts, ["吧", "把"]);
    // 同一输入串下选过的压过上下文
    rank(&mut items, usize::MAX, |s| {
        (
            u32::from(s.hit.text == "把"),
            if s.hit.text == "吧" { -1.0 } else { -6.0 },
        )
    });
    assert_eq!(items[0].hit.text, "把");
    // 同分时用户选过的、非模糊音的靠前
    for item in &mut items {
        item.weight = u32::from(item.hit.text == "把") * 3;
    }
    rank(&mut items, usize::MAX, |_| (0, -2.0));
    assert_eq!(items[0].hit.text, "把");
    for item in &mut items {
        item.weight = 3;
        item.penalty = if item.hit.text == "把" {
            FUZZY_PENALTY
        } else {
            0.0
        };
    }
    rank(&mut items, usize::MAX, |_| (0, -2.0));
    assert_eq!(items[0].hit.text, "吧");
}

#[test]
fn fewer_abbreviated_syllables_win_at_equal_coverage() {
    let mut items = vec![
        Scored {
            hit: hit("开放啊", "kai fang a", 132, true),
            full_last: true,
            coverage: 5,
            abbreviated: 1,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
        Scored {
            hit: hit("开放", "kai fang", 500_000, true),
            full_last: false,
            coverage: 5,
            abbreviated: 0,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
    ];
    rank(&mut items, usize::MAX, |_| (0, 0.0));
    assert_eq!(items[0].hit.text, "开放");
}

#[test]
fn weight_bonus_is_logarithmic_and_capped() {
    assert_eq!(weight_bonus(0), 0.0);
    assert!(weight_bonus(1) < weight_bonus(10));
    assert_eq!(weight_bonus(WEIGHT_CAP), weight_bonus(WEIGHT_CAP * 50));
    assert!(weight_bonus(u32::MAX) < 1.6);
}

#[test]
fn deduplicates_by_text_keeping_best() {
    let mut items = vec![
        Scored {
            hit: hit("西安", "xi an", 4000, false),
            full_last: true,
            coverage: 4,
            abbreviated: 0,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
        Scored {
            hit: hit("西安", "xi an", 4000, true),
            full_last: true,
            coverage: 4,
            abbreviated: 0,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        },
    ];
    rank(&mut items, usize::MAX, |_| (0, 0.0));
    assert_eq!(items.len(), 1);
    assert!(items[0].hit.exact);
}

fn candidate<'a>(text: &'a str, coverage: usize, secondary: bool) -> Scored<'a> {
    Scored {
        hit: Match {
            secondary,
            ..hit(text, "", 100, true)
        },
        full_last: true,
        coverage,
        abbreviated: 0,
        weight: 0,
        penalty: 0.0,
        tone_cost: 0,
        split: false,
    }
}

#[test]
fn a_few_words_then_single_chars_and_secondary_prefix_words_last() {
    // `rizhi`：整段 5 个字母，首音节 ri 两个；日职 来自补充词库，盖住整段照样占名额，你邮 这类补充词库的前缀词排最后
    let mut items = vec![
        candidate("日至", 5, false),
        candidate("日治", 5, false),
        candidate("日止", 5, false),
        candidate("日志", 5, false),
        candidate("日职", 5, true),
        candidate("日值", 5, false),
        candidate("日职业", 3, true),
        candidate("日制", 5, false),
        candidate("日", 2, false),
        candidate("驲", 2, false),
    ];
    arrange(
        &mut items,
        5,
        5,
        2,
        true,
        |_| false,
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(
        texts,
        [
            "日至",
            "日治",
            "日止",
            "日志",
            "日值",
            "日制",
            "日",
            "驲",
            "日职",
            "日职业"
        ]
    );
}

#[test]
fn a_single_syllable_keeps_the_ranked_order() {
    let mut items = vec![
        candidate("你", 2, false),
        candidate("尼", 2, true),
        candidate("妮", 2, false),
    ];
    arrange(
        &mut items,
        2,
        2,
        2,
        true,
        |_| false,
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts, ["你", "尼", "妮"]);
}

#[test]
fn a_single_syllable_puts_fuzzy_chars_after_the_first_typed_chars() {
    let fuzzy = |text| Scored {
        penalty: FUZZY_PENALTY,
        ..candidate(text, 2, false)
    };
    let typed = ["子", "字", "自", "兹", "仔", "紫", "姊", "资", "滋"];
    let mut items = vec![fuzzy("只"), fuzzy("之"), fuzzy("知")];
    items.extend(typed.iter().map(|text| candidate(text, 2, false)));
    items.push(candidate("孖", 2, false));
    // 这个输入串下选过的 知 不等
    arrange(
        &mut items,
        2,
        2,
        2,
        true,
        |item| item.hit.text == "知",
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    let mut expected = vec!["知"];
    expected.extend(typed);
    expected.extend(["只", "之", "孖"]);
    assert_eq!(texts, expected);
}

#[test]
fn chosen_first_syllable_chars_stay_after_prefix_words_in_multi_syllable_input() {
    // 多音节输入（如 `na jiu zhi neng ...`）：即使首音节单字「那」「拿」曾在 `na` 下被选过，
    // 也应留在单字段（且仍排在未选单字前面），不能插到前缀长词「那就只能」之前
    let mut items = vec![
        candidate("那就只能", 11, false),
        candidate("那就", 5, false),
        candidate("那", 2, false),
        candidate("拿", 2, false),
        candidate("哪", 2, false),
        candidate("纳", 2, false),
        candidate("娜", 2, false),
    ];
    arrange(
        &mut items,
        18,
        18,
        2,
        true,
        |item| matches!(item.hit.text, "那就" | "那" | "拿"),
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts, ["那就", "那就只能", "那", "拿", "哪", "纳", "娜"]);
}

#[test]
fn split_prefix_with_prior_choice_stays_in_split_behind_whole_secondary_and_singles() {
    // `gongfang`：拆碎首音节产生的短前缀（`g… o` 乖哦、`g…` 个/给）即便命中单/双字母历史，
    // 也不应绕过 `split` 沉底、抢占第一行或排到盖住整段的补充词库词（功放）与首音节单字前面
    let split_prefix = |text, coverage| Scored {
        hit: hit(text, "", 100, false),
        full_last: true,
        coverage,
        abbreviated: 1,
        weight: 0,
        penalty: 0.0,
        tone_cost: 0,
        split: true,
    };
    let mut items = vec![
        candidate("工坊", 8, false),
        candidate("攻防", 8, false),
        candidate("工房", 8, false),
        candidate("公方", 8, false),
        candidate("公房", 8, false),
        candidate("功放", 8, true),
        split_prefix("乖哦", 2),
        split_prefix("个", 1),
        split_prefix("给", 1),
        candidate("共", 4, false),
        candidate("公", 4, false),
    ];
    arrange(
        &mut items,
        8,
        8,
        4,
        true,
        |item| matches!(item.hit.text, "乖哦" | "个" | "给"),
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(
        texts,
        [
            "工坊", "攻防", "工房", "公方", "公房", "功放", "共", "公", "乖哦", "个", "给"
        ]
    );
}

#[test]
fn split_whole_word_with_prior_choice_remains_promoted() {
    // 盖住整段的拆读词（如在 `shishan` 下明确选过的 是啥呢）仍可凭本串选择留在前面
    let split_whole = Scored {
        split: true,
        ..candidate("是啥呢", 7, false)
    };
    let mut items = vec![
        candidate("石山", 7, false),
        split_whole,
        candidate("是", 3, false),
    ];
    arrange(
        &mut items,
        7,
        7,
        3,
        true,
        |item| item.hit.text == "是啥呢",
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts, ["石山", "是啥呢", "是"]);
}

#[test]
fn shorter_alternate_first_syllable_single_char_stays_in_singles() {
    // `fangan`（`fang an` / `fan gan`，first = 4）：次优切分的短首音节单字（`fan` 的 凡/反，cov = 3）
    // 应归入单字段，不能占多字词名额或靠历史插到 方 前面
    let mut items = vec![
        candidate("方案", 6, false),
        candidate("反感", 6, false),
        candidate("方", 4, false),
        candidate("放", 4, false),
        candidate("反", 3, false),
        candidate("凡", 3, false),
    ];
    arrange(
        &mut items,
        6,
        6,
        4,
        true,
        |item| item.hit.text == "反",
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts, ["方案", "反感", "方", "放", "反", "凡"]);
}

#[test]
fn first_syllable_single_char_from_split_reading_stays_in_singles() {
    // 正好读满首音节的单字即使只从拆开的切法读出（split），也留在单字段，不沉到拆读后面
    let split_first = Scored {
        split: true,
        ..candidate("明", 4, false)
    };
    let mut items = vec![
        candidate("明天", 7, false),
        candidate("命题", 7, false),
        split_first,
        candidate("名", 4, false),
        Scored {
            split: true,
            ..candidate("米", 2, false)
        },
    ];
    arrange(
        &mut items,
        7,
        7,
        4,
        true,
        |_| false,
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts, ["明天", "命题", "明", "名", "米"]);
}

#[test]
fn unworded_clean_input_isolates_split_prefixes_and_keeps_at_most_one_near_whole_fallback() {
    // 无原样整词、无可靠原样多字前缀的完整输入（`yanpai` 模型）：
    // 主词库 `NearWhole` 拆读前缀至多留 1 个在单字前兜底，其余近的排在头一批单字之后，远的排在全部单字之后
    let split_prefix = |text, coverage, secondary| Scored {
        hit: Match {
            secondary,
            ..hit(text, "", 100, false)
        },
        full_last: true,
        coverage,
        abbreviated: 0,
        weight: 0,
        penalty: 0.0,
        tone_cost: 0,
        split: true,
    };
    let mut items = vec![
        // 补充词库的 NearWhole 拆读前缀不触发单字前兜底
        split_prefix("补兜", 4, true),
        split_prefix("研判", 4, false),
        split_prefix("眼皮", 4, false),
        split_prefix("议案", 3, false),
    ];
    let chars = [
        "严", "颜", "演", "燕", "言", "眼", "沿", "研", "烟", "岩", "验",
    ];
    items.extend(chars.iter().map(|t| candidate(t, 3, false)));
    arrange(
        &mut items,
        6,
        6,
        3,
        true,
        |_| false,
        |item| match item.hit.text {
            "补兜" | "研判" | "眼皮" => SplitProximity::NearWhole,
            _ => SplitProximity::Far,
        },
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts[0], "研判");
    assert_eq!(&texts[1..10], &chars[..SINGLE_CHARS_BEFORE_SPLIT]);
    assert_eq!(&texts[10..], ["补兜", "眼皮", "岩", "验", "议案"]);
}

#[test]
fn unworded_clean_input_with_clean_prefix_does_not_let_split_prefix_jump_ahead() {
    // 已有可靠原样多字前缀（`qianliangye` 的 前两）时，拆读近似前缀（前两月）不抢到 前两 或单字前面
    let split_prefix = Scored {
        hit: hit("前两月", "qian liang yue", 47, false),
        full_last: true,
        coverage: 10,
        abbreviated: 0,
        weight: 0,
        penalty: 0.0,
        tone_cost: 0,
        split: true,
    };
    let clean_prefix = Scored {
        hit: hit("前两", "qian liang", 5000, false),
        full_last: true,
        coverage: 9,
        abbreviated: 0,
        weight: 0,
        penalty: 0.0,
        tone_cost: 0,
        split: false,
    };
    let mut items = vec![
        split_prefix,
        clean_prefix,
        candidate("前", 4, false),
        candidate("钱", 4, false),
    ];
    arrange(
        &mut items,
        11,
        11,
        4,
        true,
        |_| false,
        |item| {
            if item.hit.text == "前两月" {
                SplitProximity::NearWhole
            } else {
                SplitProximity::Far
            }
        },
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    assert_eq!(texts, ["前两", "前", "钱", "前两月"]);
}

#[test]
fn seventh_place_before_single_chars_goes_to_an_exact_homophone() {
    // 完整同音词再多，单字之前也是 7 个：多一个同音词不会让已经排进去的退出来；其余的紧跟在头一批单字之后
    let single_chars: Vec<&str> = vec![
        "据", "巨", "居", "聚", "举", "局", "剧", "具", "距", "句", "菊", "俱", "拒", "橘",
    ];
    for count in [6usize, 7, 8, 15] {
        let word_names: Vec<String> = (1..=count).map(|i| format!("词{i}")).collect();
        let mut items: Vec<Scored<'_>> = word_names
            .iter()
            .map(|name| candidate(name, 6, false))
            .collect();
        items.extend(single_chars.iter().map(|ch| candidate(ch, 2, false)));
        arrange(
            &mut items,
            6,
            6,
            2,
            true,
            |_| false,
            |_| SplitProximity::Far,
        );
        let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
        let expected_front = count.min(EXACT_WHOLE_WORDS_BEFORE_SINGLE_CHARS);
        assert_eq!(
            texts.iter().position(|t| *t == "据"),
            Some(expected_front),
            "count={count}: {texts:?}"
        );
        assert_eq!(
            &texts[expected_front..expected_front + SINGLE_CHARS_BEFORE_SPLIT],
            &single_chars[..SINGLE_CHARS_BEFORE_SPLIT],
            "count={count}: {texts:?}"
        );
        if count > expected_front {
            let seventh = format!("词{}", expected_front + 1);
            assert_eq!(
                texts[expected_front + SINGLE_CHARS_BEFORE_SPLIT],
                seventh,
                "count={count}: {texts:?}"
            );
        }
    }
}

#[test]
fn only_exact_homophones_take_the_seventh_place() {
    // 6 个完整同音主词库词 + 1 个模糊音词 + 1 个补充词库整词 + 2 条长词猜测：
    // 第 7 个位置谁都不占
    let single_chars = [
        "据", "巨", "居", "聚", "举", "局", "剧", "具", "距", "句", "菊", "俱", "拒", "橘",
    ];
    let mut items: Vec<Scored<'_>> = ["举手", "巨兽", "聚首", "拒收", "据守", "沮授"]
        .into_iter()
        .map(|w| candidate(w, 6, false))
        .collect();
    items.push(Scored {
        penalty: FUZZY_PENALTY,
        ..candidate("模糊词", 6, false)
    });
    items.push(candidate("居首", 6, true));
    items.push(Scored {
        hit: hit("举手投足", "ju shou tou zu", 500, false),
        ..candidate("举手投足", 6, false)
    });
    items.push(Scored {
        hit: hit("举手之劳", "ju shou zhi lao", 400, false),
        ..candidate("举手之劳", 6, false)
    });
    items.extend(single_chars.iter().map(|ch| candidate(ch, 2, false)));

    arrange(
        &mut items,
        6,
        6,
        2,
        true,
        |_| false,
        |_| SplitProximity::Far,
    );
    let texts: Vec<&str> = items.iter().map(|s| s.hit.text).collect();
    let (front, rest) = texts.split_at(WORDS_BEFORE_SINGLE_CHARS);
    assert!(front.iter().all(|t| t.chars().count() == 2), "{texts:?}");
    let (lead, rest) = rest.split_at(SINGLE_CHARS_BEFORE_SPLIT);
    let (typed_lead, typed_rest) = single_chars.split_at(SINGLE_CHARS_BEFORE_SPLIT);
    assert_eq!(lead, typed_lead, "{texts:?}");
    // 其余的词都在头一批单字与其余单字之间
    let expected: Vec<&str> = ["模糊词", "居首", "举手投足", "举手之劳"]
        .into_iter()
        .chain(typed_rest.iter().copied())
        .collect();
    assert_eq!(rest, expected, "{texts:?}");
}

#[test]
fn first_page_moves_the_second_emoji_before_the_seventh_word() {
    use crate::candidate::{Candidate, CandidateKind};

    let make =
        |text: &str, kind: CandidateKind, reading: Option<&str>, syllables: &[&str]| Candidate {
            text: text.to_owned(),
            kind,
            syllables: syllables.iter().map(|s| (*s).to_owned()).collect(),
            reading: reading.map(str::to_owned),
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        };
    let word = |text: &str| make(text, CandidateKind::Chinese, None, &[]);
    let emoji = |text: &str, reading: &str, syl: &[&str]| {
        make(text, CandidateKind::Emoji, Some(reading), syl)
    };

    // 7 个没选过的词 + 2 个表情：挪走第 2 个表情，7 个词与第一个单字都留在第一页
    let mut jushou = vec![
        word("举手"),
        emoji("🙋", "举手", &["ju", "shou"]),
        emoji("🙋‍♀", "举手", &["ju", "shou"]),
        word("巨兽"),
        word("聚首"),
        word("拒收"),
        word("据守"),
        word("沮授"),
        word("句首"),
        word("据"),
        word("巨"),
        word("居首"),
    ];
    keep_single_char_on_first_page(&mut jushou, true, |_| false);
    let jushou_texts: Vec<&str> = jushou.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        jushou_texts,
        [
            "举手",
            "🙋",
            "巨兽",
            "聚首",
            "拒收",
            "据守",
            "沮授",
            "句首",
            "据",
            "巨",
            "🙋‍♀",
            "居首"
        ]
    );
    let deferred = jushou.iter().find(|c| c.text == "🙋‍♀").unwrap();
    assert_eq!(deferred.reading.as_deref(), Some("举手"));
    assert_eq!(deferred.syllables, ["ju", "shou"]);

    // 没选过的词只有 6 个：两个表情都留着，挪走离单字最近的词
    let mut haode = vec![
        word("好的"),
        emoji("🫡", "好的", &["hao", "de"]),
        emoji("👌", "好的", &["hao", "de"]),
        word("好地"),
        word("好得"),
        word("好德"),
        word("耗得"),
        word("好的好的"),
        word("好大"),
        word("好"),
    ];
    keep_single_char_on_first_page(&mut haode, true, |c| c.text == "好的");
    let haode_texts: Vec<&str> = haode.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(
        haode_texts,
        [
            "好的",
            "🫡",
            "👌",
            "好地",
            "好得",
            "好德",
            "耗得",
            "好的好的",
            "好",
            "好大"
        ]
    );
}

#[test]
fn a_chosen_word_counts_toward_the_seventh_place() {
    // 选过的词不占前 6 个名额，但排在前面的已经有 7 个词时，不再给完整同音词加位置
    let names: Vec<String> = (1..=9).map(|i| format!("词{i}")).collect();
    let mut items: Vec<Scored<'_>> = names.iter().map(|n| candidate(n, 6, false)).collect();
    items.extend(["据", "巨"].map(|ch| candidate(ch, 2, false)));
    arrange(
        &mut items,
        6,
        6,
        2,
        true,
        |item| item.hit.text == "词1",
        |_| SplitProximity::Far,
    );
    assert_eq!(items[7].hit.text, "据");
}
