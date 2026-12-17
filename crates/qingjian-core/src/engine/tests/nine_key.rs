//! 九宫格：数字串出候选、整句、拼音列、选定拼音、逐词上屏。

use super::*;

fn nine_key() -> Engine {
    let mut engine = engine();
    engine.set_nine_key(true);
    engine
}

fn query(engine: &mut Engine, keys: &str) -> Query {
    engine.set_input(keys);
    engine.query().unwrap()
}

fn texts_of(query: &Query) -> Vec<&str> {
    query
        .candidates
        .items
        .iter()
        .map(|c| c.text.as_str())
        .collect()
}

#[test]
fn digits_find_words_across_readings() {
    // 52432：kai fa / kai fb…，词库里读得通的只有 开发
    let mut engine = nine_key();
    let query = query(&mut engine, "52432");
    assert_eq!(texts_of(&query)[0], "开发");
    assert_eq!(query.marked_text(), "kai'fa");
}

#[test]
fn unfinished_last_syllable_reads_as_prefix() {
    // 5243：kai f… → 开发、开放、开饭 都该在
    let mut engine = nine_key();
    let query = query(&mut engine, "5243");
    let texts = texts_of(&query);
    assert!(texts.contains(&"开发") && texts.contains(&"开放") && texts.contains(&"开饭"));
}

#[test]
fn prefix_words_allow_word_by_word_commit() {
    // 52432943：开发者（kai fa zhe）的码；先选 开发，剩下 943 接着组句（开发 先留着，整段选完才上屏）
    let mut engine = nine_key();
    let query = query(&mut engine, "52432943");
    let kaifa = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .cloned()
        .unwrap();
    assert_eq!(engine.commit(&kaifa), "");
    assert_eq!(engine.held_text(), "开发");
    assert_eq!(engine.composition().text(), "943");
}

#[test]
fn enter_commits_the_spelled_pinyin_not_the_digits() {
    let mut engine = nine_key();
    engine.set_input("52432");
    assert_eq!(engine.take_raw(), "kaifa");
    assert!(engine.composition().is_empty());
}

#[test]
fn committing_consumes_the_separator() {
    let mut engine = nine_key();
    let query = query(&mut engine, "94'26");
    let xian = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "西安")
        .cloned()
        .unwrap();
    engine.commit(&xian);
    assert!(engine.composition().is_empty());
}

#[test]
fn pinyin_choices_list_first_open_position() {
    let mut engine = nine_key();
    let query = query(&mut engine, "52432");
    // 524：kai 之外还有 lai 这个同码音节；带候选的 kai 排最前
    assert_eq!(query.pinyin_choices[0], "kai");
    assert!(query.pinyin_choices.iter().any(|choice| choice == "lai"));
}

#[test]
fn pinyin_choices_also_offer_shorter_syllables_and_letters() {
    // 643226：完整音节（含短音节）全列在前，单字母兜底在后
    let mut engine = nine_key();
    let query = query(&mut engine, "643226");
    let choices = &query.pinyin_choices;
    for wanted in ["nie", "mie", "ni", "mi", "n", "m", "o"] {
        assert!(
            choices.iter().any(|c| c == wanted),
            "{wanted} 不在 {choices:?}"
        );
    }
    let at = |s: &str| choices.iter().position(|c| c == s).unwrap();
    assert!(at("nie") < at("n") && at("ni") < at("n"), "{choices:?}");
}

#[test]
fn shorter_syllables_follow_the_candidates_that_read_them() {
    // 6433：最优结构切法是 nie'e，但首选「你的」读 ni de，拼音列应把 ni 排第一，不被没候选的 nie / mie 压在下面
    let mut engine = Engine::new(Dictionary::parse("你的\tni de\t9000\n").unwrap());
    engine.set_nine_key(true);
    let query = query(&mut engine, "6433");
    let choices = &query.pinyin_choices;
    let at = |s: &str| choices.iter().position(|c| c == s).unwrap();
    assert_eq!(choices[0], "ni", "{choices:?}");
    assert!(at("ni") < at("nie") && at("ni") < at("mie"), "{choices:?}");
    assert!(at("ni") < at("mi"), "{choices:?}");
}

#[test]
fn single_reading_first_segment_still_opens_pinyin_choices() {
    // 584826：结构切法首位 584 只有 kui 一种完整写法，但输入仍是数字未选定，不能跳过它去列 826 的 tan / tao；
    // 左侧拼音列应列出 lv / kui / ku 等首音节，选定 ku 后出「库管」
    let dict = Dictionary::parse(
        "旅馆\tlv guan\t9000\n窥探\tkui tan\t7000\n溃逃\tkui tao\t6000\n库管\tku guan\t5000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    let query = query(&mut engine, "584826");
    let choices = &query.pinyin_choices;
    assert_eq!(&choices[..3], ["lv", "kui", "ku"], "{choices:?}");
    assert!(
        !choices.iter().any(|c| c == "tan" || c == "tao"),
        "首段未选定，不应跳到第二段：{choices:?}"
    );
    // 拼音行应跟着首选「旅馆」的切法走，不显示 kui'tao
    assert_eq!(query.marked_text(), "lü'guan");

    // 选定 ku 后拆成 ku'4826，首选即为「库管」，拼音列切到第二段 4826
    assert!(engine.pin_nine_key("ku"));
    assert_eq!(engine.composition().text(), "ku'4826");
    let pinned = engine.query().unwrap();
    assert_eq!(texts_of(&pinned)[0], "库管");
    assert!(pinned.pinyin_choices.iter().any(|c| c == "guan"));

    // 单独输入单解数字码 584 时也不为空，选定 kui 后才算定下
    let solo = self::query(&mut engine, "584");
    assert!(
        solo.pinyin_choices.iter().any(|c| c == "kui")
            && solo.pinyin_choices.iter().any(|c| c == "ku"),
        "{:?}",
        solo.pinyin_choices
    );
    assert!(engine.pin_nine_key("kui"));
    assert!(engine.query().unwrap().pinyin_choices.is_empty());
}

#[test]
fn unmatched_pinyin_choices_follow_frequency_and_user_habit() {
    // 584826 下只有「窥探」(kui tan) 命中两字词，lu / ju 都没进候选：
    // 没进候选的音节应按词库字频（路 > 句）排，而不是字母序 ju < lu
    let dict = Dictionary::parse("窥探\tkui tan\t9000\n路\tlu\t6000\n句\tju\t2000\n").unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    let query = query(&mut engine, "584826");
    let at = |s: &str| query.pinyin_choices.iter().position(|c| c == s).unwrap();
    assert_eq!(query.pinyin_choices[0], "kui", "{:?}", query.pinyin_choices);
    assert!(at("lu") < at("ju"), "{:?}", query.pinyin_choices);

    // 用户常选「句」后，未进当前整词候选的 ju 凭借用户习惯压过 lu
    let mut learner = HashMap::new();
    learner.insert("句".to_owned(), 50);
    let mut engine = Engine::new(
        Dictionary::parse("窥探\tkui tan\t9000\n路\tlu\t6000\n句\tju\t2000\n").unwrap(),
    )
    .with_learner(Box::new(CountingLearner(learner)));
    engine.set_nine_key(true);
    let query = self::query(&mut engine, "584826");
    let at = |s: &str| query.pinyin_choices.iter().position(|c| c == s).unwrap();
    assert_eq!(query.pinyin_choices[0], "kui", "{:?}", query.pinyin_choices);
    assert!(at("ju") < at("lu"), "{:?}", query.pinyin_choices);
}

#[test]
fn pinning_a_shorter_syllable_splits_after_it() {
    let mut engine = nine_key();
    engine.set_input("643226");
    assert!(engine.pin_nine_key("ni"));
    assert_eq!(engine.composition().text(), "ni'3226");
    engine.set_input("643226");
    assert!(engine.pin_nine_key("n"));
    assert_eq!(engine.composition().text(), "n'43226");
}

#[test]
fn pinning_replaces_digits_with_letters() {
    let mut engine = nine_key();
    engine.set_input("52432");
    assert!(engine.pin_nine_key("kai"));
    assert_eq!(engine.composition().text(), "kai'32");
    let query = engine.query().unwrap();
    assert_eq!(texts_of(&query)[0], "开发");
    // 第一个位置定了，拼音列换成第二个位置的写法
    assert!(query.pinyin_choices.iter().any(|choice| choice == "fa"));
    assert!(!engine.pin_nine_key("zzz"));
}

#[test]
fn choice_learning_is_keyed_by_pinyin() {
    let mut engine = engine().with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_nine_key(true);
    engine.set_input("52432");
    let candidate = engine.query().unwrap().candidates.items[0].clone();
    let (consumed, input) = engine.consumed_by(&candidate);
    assert_eq!((consumed, input.as_str()), (5, "kaifa"));
}

#[test]
fn calendar_shortcuts_need_pinned_letters() {
    let shortcut = |query: &Query| {
        query
            .candidates
            .items
            .iter()
            .any(|c| c.kind == CandidateKind::Shortcut)
    };
    // 数字串 77 不认 rq
    let mut engine = nine_key();
    assert!(!shortcut(&query(&mut engine, "77")));
    // 拼音列把 r、q 都定下来了才出日期
    let mut engine = nine_key();
    assert!(shortcut(&query(&mut engine, "r'q")));
    // 全拼的 时间（7445426）跟着现在的时间
    let mut engine = Engine::new(Dictionary::parse(KEYWORDS).unwrap());
    engine.set_nine_key(true);
    let query = query(&mut engine, "7445426");
    let texts = texts_of(&query);
    let at = texts.iter().position(|t| *t == "时间").unwrap();
    assert!(texts[at + 1].contains(':'), "{texts:?}");
}

#[test]
fn interjection_spellings_are_in_the_pinyin_column() {
    let mut engine = nine_key();
    for (keys, spelling) in [("64", "ng"), ("46", "hm"), ("464", "hng")] {
        let query = query(&mut engine, keys);
        assert!(
            query.pinyin_choices.iter().any(|c| c == spelling),
            "{keys}: {:?}",
            query.pinyin_choices
        );
    }
}

#[test]
fn pinned_ng_gives_en_first_and_commits_its_span() {
    // 64 选定 ng 后 嗯 排第一；后面还有数字时选了 嗯 剩下的接着打
    let mut engine = nine_key();
    engine.set_input("6452432");
    assert!(engine.pin_nine_key("ng"));
    assert_eq!(engine.composition().text(), "ng'52432");
    let query = engine.query().unwrap();
    assert_eq!(texts_of(&query)[0], "嗯");
    assert!(query.marked_text().starts_with("ng'"));
    let en = query.candidates.items[0].clone();
    engine.commit(&en);
    assert_eq!(engine.composition().text(), "52432");
}

#[test]
fn single_n_or_m_offers_the_interjection_but_stays_an_initial() {
    let mut engine = nine_key();
    engine.set_input("6");
    assert!(engine.pin_nine_key("m"));
    let query = engine.query().unwrap();
    assert!(texts_of(&query).iter().take(2).any(|t| *t == "呣"));
    // 后面还有键时 m 是简拼声母，不插 呣
    engine.set_input("6");
    assert!(engine.pin_nine_key("n"));
    engine.set_input("n'6");
    let query = engine.query().unwrap();
    assert!(!texts_of(&query).contains(&"嗯"));
}

#[test]
fn interjection_is_not_cut_out_of_a_longer_pinned_syllable() {
    // 选定 hang 后不该再切出 ha + ng
    let (shapes, _) = crate::nine_key::segment("hang", crate::nine_key::Keypad::Nine);
    assert!(
        shapes
            .iter()
            .all(|shape| shape.positions.iter().all(|p| p.alternatives != ["ng"])),
        "{shapes:?}"
    );
}

#[test]
fn pinned_syllables_are_marked_and_back_out_whole() {
    let mut engine = nine_key();
    engine.set_input("52432");
    assert_eq!(engine.nine_key_pinned(), 0);
    assert!(engine.pin_nine_key("kai"));
    assert_eq!(engine.composition().text(), "kai'32");
    assert_eq!(engine.nine_key_pinned(), 3);
    assert!(engine.pin_nine_key("fa"));
    assert_eq!(engine.composition().text(), "kai'fa");
    assert_eq!(engine.nine_key_pinned(), 6);
    // 退格先把刚选定的 fa 整个退回数字，再一个个删数字
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "kai'32");
    assert_eq!(engine.nine_key_pinned(), 3);
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "kai'3");
    // 选定时接的 `'` 随最后一个键一起去掉
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "kai");
    // 删到更早选定的 kai：一样先取消选定、退回数字，再删键
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "524");
    assert_eq!(engine.nine_key_pinned(), 0);
}

#[test]
fn held_words_go_back_before_pinned_syllables() {
    let mut engine = nine_key();
    engine.set_input("52432");
    assert!(engine.pin_nine_key("kai"));
    let kai = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "开")
        .unwrap();
    engine.commit(&kai);
    assert_eq!(engine.held_text(), "开");
    // 选定音节不把留着的词清掉
    assert!(engine.pin_nine_key("fa"));
    assert_eq!(engine.held_text(), "开");
    // 光标在末尾：退格撤回留着的词，它的拼音接回组句
    assert!(engine.backspace(false).consumed());
    assert!(engine.held_text().is_empty());
    assert_eq!(
        engine.composition().text(),
        "kai'fa",
        "撤回来的拼音要接着给候选"
    );
    // 再退一格：末尾那个选定的音节退回成数字
    assert!(engine.backspace(false).consumed());
    assert_eq!(engine.composition().text(), "kai'32");
}

#[test]
fn an_unpinned_syllable_keeps_the_reading_the_user_picked() {
    // 64：词库里 米 比 你 常用，默认读 mi；选过 ni 再退回成数字仍读 ni
    let words = "米\tmi\t9000\n你\tni\t5000\n";
    let mut engine = Engine::new(Dictionary::parse(words).unwrap());
    engine.set_nine_key(true);
    engine.set_input("64");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "米");
    assert!(engine.pin_nine_key("ni"));
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "64");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "你");
    assert_eq!(query.marked_text(), "ni");
    // 再打新键就不再偏向
    engine.push('4');
    engine.backspace(false);
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "米");
}

#[test]
fn unified_dag_finds_sentence_beyond_structural_beam_and_aligns_preedit() {
    // 五段连续 584826 重复（30 键）：每段至少有 584+826（结构更优：长音节在前）与 58+4826 两种完整切法，
    // 共 2^5 = 32 种完整形状；纯结构 BEAM=12 会把全走 58+4826 的切法挤掉，统一 DAG 能一次找到并精确对齐拼音行
    let dict = Dictionary::parse("旅馆\tlv guan\t9000\n窥\tkui\t50\n探\ttan\t50\n").unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    let keys = "584826".repeat(5);
    let query = query(&mut engine, &keys);
    assert_eq!(texts_of(&query)[0], "旅馆旅馆旅馆旅馆旅馆");
    assert_eq!(
        query.marked_text(),
        "lü'guan'lü'guan'lü'guan'lü'guan'lü'guan"
    );
    let sentence = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&sentence), "旅馆旅馆旅馆旅馆旅馆");
    assert!(engine.composition().is_empty());
}

#[test]
fn trailing_complete_syllable_does_not_expand_to_longer_prefix_in_sentence() {
    // 8847426 (tui piao)：7426 本身是完整音节（piao / shan），整句不应借末尾前缀把 shan 扩成高频的 shang（上）
    let dict =
        Dictionary::parse("宁愿\tning yuan\t9000\n退票\ttui piao\t3000\n腿上\ttui shang\t50000\n")
            .unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    let query = query(&mut engine, "646498268847426");
    assert_eq!(texts_of(&query)[0], "宁愿退票");
    assert_eq!(query.marked_text(), "ning'yuan'tui'piao");
}

#[test]
fn complete_sentence_is_not_hijacked_by_mid_word_single_digit_initial() {
    // 78746878326 (ru shou qu dao)：完整路径存在时，中间的 7468（shou）不被拆成单码简拼 7(s) + 468(hou)
    let dict = Dictionary::parse(
        "入手\tru shou\t5000\n渠道\tqu dao\t5000\n去世\tqu shi\t90000\n后\thou\t90000\n入党\tru dang\t90000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    let query = query(&mut engine, "78746878326");
    assert_eq!(texts_of(&query)[0], "入手渠道");
    assert_eq!(query.marked_text(), "ru'shou'qu'dao");
}

#[test]
fn single_char_mode_keeps_first_syllable_chars_when_words_exceed_limit() {
    // 构造超过 MAX_CANDIDATES（500）条覆盖更长的两字词 + 首音节单字，
    // 确认九宫格多音节切到单字模式时单字不会被长词挤光而退回显示词语。
    let mut dict_text = String::from("有\tyou\t9000\n游\tyou\t8000\n又\tyou\t7000\n");
    for i in 0..600u32 {
        let a = char::from_u32(0x4E00 + (i / 30)).unwrap();
        let b = char::from_u32(0x4F00 + (i % 30)).unwrap();
        dict_text.push_str(&format!("{a}{b}\tyou xie\t{}\n", 20000 - i));
    }
    let mut engine = Engine::new(Dictionary::parse(&dict_text).unwrap());
    engine.set_nine_key(true);
    engine.set_input("968943");

    // 正常模式：多字词仍在前面
    let normal = engine.query().unwrap();
    assert!(normal.candidates.items[0].text.chars().count() >= 2);

    // 单字模式：全部候选必须是单字，不能退回词语
    assert!(engine.toggle_single_chars());
    let single = engine.query().unwrap();
    let texts = texts_of(&single);
    assert!(!texts.is_empty());
    assert!(
        texts.iter().all(|t| t.chars().count() == 1),
        "单字模式下出现多字词: {:?}",
        &texts[..texts.len().min(10)]
    );
    assert!(texts.contains(&"有") && texts.contains(&"游"));
}

#[test]
fn chosen_three_char_word_stays_ahead_of_nine_key_sentence() {
    struct SingleCharModel;
    impl sentence::LanguageModel for SingleCharModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            matches!(word, "做" | "上" | "叫").then_some(-2.0)
        }
    }
    let dictionary =
        "左上角\tzuo shang jiao\t155\n做\tzuo\t90000\n上\tshang\t90000\n叫\tjiao\t90000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(SingleCharModel))
        .with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_nine_key(true);

    let before = query(&mut engine, "986742645426");
    assert_eq!(texts_of(&before)[0], "做上叫");
    assert_eq!(texts_of(&before)[1], "左上角");

    let word = before
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "左上角" && c.kind == CandidateKind::Chinese)
        .unwrap();
    engine.commit(&word);

    let after = query(&mut engine, "986742645426");
    assert_eq!(texts_of(&after)[0], "左上角");
    assert_eq!(texts_of(&after)[1], "做上叫");
}

#[test]
fn chosen_two_char_word_beats_nine_key_sentence_after_two_selections() {
    struct SingleCharModel;
    impl sentence::LanguageModel for SingleCharModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            matches!(word, "一" | "接").then_some(-2.0)
        }
    }
    let dictionary = "已接\tyi jie\t120\n一\tyi\t90000\n接\tjie\t90000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(SingleCharModel))
        .with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_nine_key(true);

    let pick_word = |engine: &mut Engine| {
        let q = query(engine, "94543");
        let word = q
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "已接" && c.kind == CandidateKind::Chinese)
            .unwrap();
        engine.commit(&word);
    };

    let before = query(&mut engine, "94543");
    assert_eq!(texts_of(&before)[0], "一接");
    assert_eq!(texts_of(&before)[1], "已接");

    pick_word(&mut engine);
    assert_eq!(texts_of(&query(&mut engine, "94543"))[0], "一接");

    pick_word(&mut engine);
    let after = query(&mut engine, "94543");
    assert_eq!(texts_of(&after)[0], "已接");
    assert_eq!(texts_of(&after)[1], "一接");
}

#[test]
fn fuzzy_pinyin_finds_words_sentences_and_virtual_syllables() {
    let dictionary = concat!(
        "知道\tzhi dao\t9000\n",
        "字\tzi\t5000\n",
        "知\tzhi\t4000\n",
        "装\tzhuang\t8000\n",
        "你\tni\t9000\n",
        "里\tli\t6000\n",
        "单\tdan\t8000\n",
        "当\tdang\t6000\n",
        "今天\tjin tian\t9000\n",
    );
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_nine_key(true);

    // 没开模糊音时 94326(zi'dao) 不出 知道，98264(zuang) 不出 装
    assert!(!texts_of(&query(&mut engine, "94326")).contains(&"知道"));
    assert!(!texts_of(&query(&mut engine, "98264")).contains(&"装"));

    // 开 z=zh：94 出 知，94326 出 知道且拼音行保持 1 键 1 字母，虚拟音节 98264(zuang) 出 装
    engine.set_fuzzy(FuzzyRules {
        z_zh: true,
        n_l: true,
        an_ang: true,
        ..FuzzyRules::default()
    });

    assert!(texts_of(&query(&mut engine, "94")).contains(&"知"));
    let zd = query(&mut engine, "94326");
    assert_eq!(texts_of(&zd)[0], "知道");
    assert_eq!(zd.marked_text(), "zi'dao");

    let zuang = query(&mut engine, "98264");
    assert_eq!(texts_of(&zuang)[0], "装");
    assert_eq!(zuang.marked_text(), "zuang");

    // n=l：54(li) 出 你；an=ang：3264(dang) 出 单
    assert!(texts_of(&query(&mut engine, "54")).contains(&"你"));
    assert!(texts_of(&query(&mut engine, "3264")).contains(&"单"));

    // 整句走模糊音：546842694326 (jin tian zi dao) → 今天知道
    let sentence = query(&mut engine, "546842694326");
    assert_eq!(texts_of(&sentence)[0], "今天知道");
    assert_eq!(sentence.marked_text(), "jin'tian'zi'dao");
}

#[test]
fn fuzzy_partial_commit_consumes_exact_typed_digits() {
    let dictionary = "知\tzhi\t8000\n道\tdao\t8000\n自\tzi\t8000\n己\tji\t8000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_nine_key(true);
    engine.set_fuzzy(FuzzyRules {
        z_zh: true,
        ..FuzzyRules::default()
    });

    // 94326 (zi'dao) 选「知」(zhi，3 字母)，只应消耗 2 个数字 94，留下 326
    let q = query(&mut engine, "94326");
    let zhi = q
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "知")
        .unwrap();
    assert_eq!(engine.commit(&zhi), "");
    assert_eq!(engine.held_text(), "知");
    assert_eq!(engine.composition().text(), "326");
    engine.clear();

    // 94454 (zhi'ji) 选「自」(zi，2 字母)，应消耗 3 个数字 944，留下 54
    let q = query(&mut engine, "94454");
    let zi = q
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "自")
        .unwrap();
    assert_eq!(engine.commit(&zi), "");
    assert_eq!(engine.held_text(), "自");
    assert_eq!(engine.composition().text(), "54");
}

#[test]
fn english_mixed_input_finds_words_and_respects_options() {
    let dict = Dictionary::parse("洗涤\txi di\t9000\n好\thao\t9000\n哦了\to le\t5000\n").unwrap();
    let english = WordList::parse(
        "app\tapp\t4860\nOK\tok\t5140\nWiFi\twifi\t3940\nGitHub\tgithub\t3180\nIan\tian\t4320\n",
    )
    .unwrap();
    let mut engine = Engine::new(dict).with_english(english);
    engine.set_nine_key(true);

    // 277(app) / 448482(GitHub)：拼音切分不通顺，精确英文词排第一且拼音行显示原词
    let app = query(&mut engine, "277");
    assert_eq!(texts_of(&app)[0], "app");
    assert_eq!(app.candidates.items[0].kind, CandidateKind::English);
    assert_eq!(app.marked_text(), "app");

    let gh = query(&mut engine, "448482");
    assert_eq!(texts_of(&gh)[0], "GitHub");
    assert_eq!(gh.marked_text(), "GitHub");
    let gh_cand = gh.candidates.items[0].clone();
    assert_eq!(engine.commit(&gh_cand), "GitHub");
    assert!(engine.composition().is_empty());

    // 9434(WiFi)：中文有完整切分「洗涤」，中文留第一、WiFi 排第二
    let wifi = query(&mut engine, "9434");
    assert_eq!(texts_of(&wifi)[0], "洗涤");
    assert_eq!(texts_of(&wifi)[1], "WiFi");

    // 65(OK)：2 键英文未学过时让中文先，OK 在第二
    let ok = query(&mut engine, "65");
    assert_eq!(texts_of(&ok)[0], "哦了");
    assert_eq!(texts_of(&ok)[1], "OK");

    // 426(好)：正常 3 键中文音节不被中频 3 字母人名 Ian 干扰
    let hao = query(&mut engine, "426");
    assert_eq!(texts_of(&hao)[0], "好");
    assert!(!texts_of(&hao).contains(&"Ian"));

    // english_min_position 与 english_in_chinese 开关生效
    engine.set_english_min_position(2);
    let wifi2 = query(&mut engine, "9434");
    assert_eq!(texts_of(&wifi2)[1], "WiFi");

    engine.set_english_in_chinese(false);
    assert!(!texts_of(&query(&mut engine, "277")).contains(&"app"));
    assert!(!texts_of(&query(&mut engine, "9434")).contains(&"WiFi"));

    // 965(wo'j… vs XML)：前段已是完整双键中文音节 `wo`，末尾仅声母前缀时英文 `XML` 不抢中文首候选
    let dict2 = Dictionary::parse("我\two\t9000\n我就\two jiu\t8000\n").unwrap();
    let english2 = WordList::parse("XML\txml\t3900\n").unwrap();
    let mut engine2 = Engine::new(dict2).with_english(english2);
    engine2.set_nine_key(true);
    let woj = query(&mut engine2, "965");
    assert_ne!(texts_of(&woj)[0], "XML");
    assert!(texts_of(&woj).contains(&"XML"));
}

#[test]
fn pinned_syllable_is_not_hijacked_by_abbreviated_resplit_sentence() {
    // 复现真实 bug：九键手动选定 `hui'chao'zhi'hou` 后，已选定的 `chao` 不得被拆成 `c'hao` 拼出「灰常好之后」
    let dict = Dictionary::parse(
        "灰\thui\t5000\n潮\tchao\t3000\n灰潮\thui chao\t1000\n之后\tzhi hou\t9000\n灰常\thui chang\t90000\n好\thao\t90000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dict);
    engine.set_nine_key(true);
    let q = query(&mut engine, "hui'chao'zhi'hou");
    assert_eq!(texts_of(&q)[0], "灰潮之后");
    assert_eq!(q.marked_text(), "hui'chao'zhi'hou");
}

#[test]
fn nine_key_backspace_does_not_unpin_letters_in_english_or_question_mode() {
    let dict = Dictionary::parse("好\thao\t5000\n").unwrap();
    let english = WordList::parse("hello\thello\t5000\n").unwrap();
    let mut engine = Engine::new(dict).with_english(english);
    engine.set_nine_key(true);

    // 九宫格切英文 26 键时 engine.nine_key 仍为真，按退格只删末字母，不得把整串字母退回成九键数字
    engine.set_english_mode(true);
    for ch in "hello".chars() {
        engine.push(ch);
    }
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "hell");

    // 问字模式同样不得把字母转成数字
    engine.clear();
    engine.set_english_mode(false);
    for ch in "umumu".chars() {
        engine.push(ch);
    }
    engine.backspace(false);
    assert_eq!(engine.composition().text(), "umum");
}
