//! 查词、切分、光标与上屏消耗。

use super::*;
use crate::ranking::FIRST_SINGLE_CHAR_BY;

#[test]
fn exact_word_first_then_longer_then_prefix_expansions_then_prefix_words() {
    assert_eq!(texts("kaifa"), ["开发", "开放", "开饭", "开发者", "开"]);
}

#[test]
fn partial_last_syllable_expands() {
    assert_eq!(texts("kaif"), ["开放", "开发", "开饭", "开发者", "开"]);
}

#[test]
fn initials_match_abbreviated_words_and_commit_consumes_letters() {
    let all = texts("kf");
    assert_eq!(all[0], "开放"); // 同为简拼命中，按词频
    assert!(all.contains(&"开发".to_owned()) && all.contains(&"咖啡".to_owned()));

    let mut engine = engine();
    engine.set_input("kfzhe");
    let kaifa = engine
        .query()
        .unwrap()
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .unwrap()
        .clone();
    engine.commit(&kaifa);
    assert_eq!(engine.composition().text(), "zhe");
}

#[test]
fn unparsable_tail_is_kept_aside() {
    let mut engine = engine();
    // kaiv 唯一的纠法是删掉刚敲的 v，那不算纠错：v 留作尾巴等下一键（kaifv 会被纠成 kaifa）
    engine.set_input("kaiv");
    let query = engine.query().unwrap();
    assert!(query.correction.is_none());
    assert_eq!(query.tail, "v");
    assert_eq!(query.marked_text(), "kai'v");
    assert_eq!(query.candidates.items[0].text, "开");

    let kaifa = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .unwrap()
        .clone();
    engine.commit(&kaifa);
    assert_eq!(engine.composition().text(), "v");
    // 剩下的 v 进表达式模式：没候选但也不报错
    assert!(engine.query().unwrap().candidates.items.is_empty());
}

#[test]
fn cursor_edits_requery_from_the_start_and_map_into_marked_text() {
    let mut engine = engine();
    engine.set_input("kaifa");
    engine.move_cursor_left();
    engine.move_cursor_left();
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "kai'fa");
    assert_eq!(query.marked_cursor(), 3); // kai|'fa

    engine.push('n');
    let query = engine.query().unwrap();
    assert_eq!(query.text, "kainfa");
    assert_eq!(query.marked_cursor(), 5); // kai'n|'fa

    engine.set_input("xi'an");
    engine.move_cursor_left();
    engine.move_cursor_left();
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "xi'an");
    assert_eq!(query.marked_cursor(), 3); // xi'|an，紧跟用户自己敲的 '
}

#[test]
fn shifted_brackets_punctuate_to_corner_quotes() {
    // macOS 上 ⇧[ / ⇧] 产生的字符是 { / }，全角标点下应出「」而不是放行半角花括号（issue #228）
    let mut engine = engine();
    assert_eq!(engine.punctuate('{'), Some("「"));
    assert_eq!(engine.punctuate('}'), Some("」"));
}

#[test]
fn punctuation_follows_committed_text() {
    let mut engine = engine();
    assert_eq!(engine.punctuate(','), Some("，"));
    engine.note_passthrough('3');
    assert_eq!(engine.punctuate('.'), None);
    engine.set_input("kaifa");
    let kaifa = engine.query().unwrap().candidates.items[0].clone();
    engine.commit(&kaifa);
    assert_eq!(engine.punctuate('.'), Some("。"));
}

#[test]
fn marked_text_joins_best_segmentation_with_apostrophes() {
    let mut engine = engine();
    engine.set_input("kaifa");
    assert_eq!(engine.query().unwrap().marked_text(), "kai'fa");
    engine.set_input("kf");
    assert_eq!(engine.query().unwrap().marked_text(), "k'f");
}

#[test]
fn prefix_words_appear_after_full_matches() {
    // 开放 / 开饭 来自 `kai f… a zhe` 这种把 `fa` 拆开的切分，`kai fa zhe` 读得通时排到最后，单字 开 在它们前面
    let all = texts("kaifazhe");
    assert_eq!(&all[..2], ["开发者", "开发"]);
    let mut last = all[all.len() - 2..].to_vec();
    last.sort();
    assert_eq!(last, ["开放", "开饭"]);
    assert!(all.contains(&"开".to_owned()));
}

fn texts_in(dictionary: &str, input: &str) -> Vec<String> {
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_input(input);
    engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind != CandidateKind::Sentence)
        .map(|c| c.text)
        .collect()
}

pub(super) fn position(all: &[String], text: &str) -> usize {
    all.iter()
        .position(|t| t == text)
        .unwrap_or_else(|| panic!("{text} 不在候选里：{all:?}"))
}

#[test]
fn single_chars_come_before_guessed_words_and_split_readings() {
    // 整段读得通（`shi shan`）但词库里没有想要的词：猜出来的长词至多三条，然后是首音节的单字，
    // 拆开 `shan` 读出来的（`shi s… h… an` 的 事实、`shi sha n…` 的 是啥呢）排在单字后面
    let dictionary = concat!(
        "是\tshi\t9000\n时\tshi\t8000\n石山\tshi shan\t100\n",
        "时尚\tshi shang\t9000\n世上\tshi shang\t8000\n史上\tshi shang\t7000\n事上\tshi shang\t6000\n",
        "时尚潮流\tshi shang chao liu\t5000\n事实\tshi shi\t9000\n是啥呢\tshi sha ne\t9000\n",
    );
    let all = texts_in(dictionary, "shishan");
    assert_eq!(all[0], "石山");
    for guess in ["时尚", "世上", "史上"] {
        assert!(position(&all, guess) < position(&all, "是"), "{all:?}");
    }
    for later in ["事上", "时尚潮流", "事实", "是啥呢"] {
        assert!(position(&all, "时") < position(&all, later), "{all:?}");
    }
}

#[test]
fn long_input_without_a_word_offers_the_first_syllables_chars_after_a_few_words() {
    // #769：整段没有词时，盖住开头几个音节的词至多几个，接着就是首音节的单字，不穿插也不用翻几页
    let dictionary = concat!(
        "实验室\tshi yan shi\t9000\n十堰市\tshi yan shi\t8000\n试验室\tshi yan shi\t7000\n",
        "实验\tshi yan\t9000\n试验\tshi yan\t8000\n是\tshi\t9000\n时\tshi\t8000\n十\tshi\t7000\n",
    );
    let all = texts_in(dictionary, "shiyanshiqing");
    assert_eq!(
        &all[..8],
        [
            "实验室",
            "十堰市",
            "试验室",
            "实验",
            "试验",
            "是",
            "时",
            "十"
        ]
    );
}

#[test]
fn sentences_and_many_words_still_leave_a_first_syllable_char_on_the_first_page() {
    // #769：整句与词合起来占满第一页时，第一个单字最晚在第 9 位，让出来的词排在单字后面
    let dictionary = concat!(
        "实验室\tshi yan shi\t9000\n十堰市\tshi yan shi\t8000\n试验室\tshi yan shi\t7000\n",
        "实验师\tshi yan shi\t6000\n实验\tshi yan\t9000\n试验\tshi yan\t8000\n饰演\tshi yan\t7000\n",
        "是\tshi\t9000\n时\tshi\t8000\n情\tqing\t9000\n轻\tqing\t8000\n清\tqing\t7000\n",
    );
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_input("shiyanshiqing");
    let items = engine.query().unwrap().candidates.items;
    let texts: Vec<&str> = items.iter().map(|c| c.text.as_str()).collect();
    let sentences = items
        .iter()
        .take_while(|c| c.kind == CandidateKind::Sentence)
        .count();
    assert!(sentences >= 3, "{texts:?}");
    let first = position_of(&texts, "是");
    assert!(first < FIRST_SINGLE_CHAR_BY, "{texts:?}");
    assert_eq!(texts[first + 1], "时", "{texts:?}");
    assert!(position_of(&texts, "饰演") > first, "{texts:?}");
}

fn position_of(texts: &[&str], text: &str) -> usize {
    texts.iter().position(|t| *t == text).unwrap_or(usize::MAX)
}

#[test]
fn ambiguous_segmentation_merges_results() {
    let all = texts("xian");
    assert_eq!(all[0], "先");
    assert!(all.contains(&"西安".to_owned()));
}

#[test]
fn complete_syllable_that_is_also_prefix_expands_after_exact() {
    // 下 是完整命中；先 / 想 来自 xia → xian / xiang 的前缀扩展；西安 来自 xi + a… 的次级切分
    assert_eq!(texts("xia"), ["下", "先", "想", "西安"]);
}

#[test]
fn keyboard_u_umlaut_spelling_matches_canonical_dictionary_keys() {
    let dictionary =
        Dictionary::parse("策略\tce lve\t9000\n虐待\tnve dai\t8000\n学习\txue xi\t7000\n").unwrap();
    let mut engine = Engine::new(dictionary);

    engine.set_input("celue");
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "ce'lüe");
    assert_eq!(query.candidates.items[0].text, "策略");
    assert_eq!(query.candidates.items[0].syllables, ["ce", "lve"]);
    let strategy = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&strategy), "策略");
    assert!(engine.composition().is_empty());

    engine.set_input("nuedai");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "虐待");

    engine.set_input("xuexicelue");
    let sentence = &engine.query().unwrap().candidates.items[0];
    assert_eq!(sentence.text, "学习策略");
    assert_eq!(sentence.kind, CandidateKind::Sentence);
}

#[test]
fn keyboard_v_after_jqxy_matches_u_dictionary_keys() {
    let dictionary =
        Dictionary::parse("提取\tti qu\t9000\n去留\tqu liu\t8000\n学习\txue xi\t7000\n").unwrap();
    let mut engine = Engine::new(dictionary);

    engine.set_input("tiqv");
    let query = engine.query().unwrap();
    assert_eq!(query.marked_text(), "ti'qu");
    assert_eq!(query.candidates.items[0].text, "提取");
    assert_eq!(query.candidates.items[0].syllables, ["ti", "qu"]);

    engine.set_input("qvliu");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "去留");

    engine.set_input("xuexiqvliu");
    let sentence = &engine.query().unwrap().candidates.items[0];
    assert_eq!(sentence.text, "学习去留");
    assert_eq!(sentence.kind, CandidateKind::Sentence);
}

#[test]
fn empty_input_is_an_error() {
    assert_eq!(engine().query().unwrap_err(), ParseError::Empty);
}

#[test]
fn commit_consumes_only_the_candidate_syllables() {
    let mut engine = engine();
    engine.set_input("kaifazhe");
    let kaifa = engine
        .query()
        .unwrap()
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .unwrap()
        .clone();
    assert_eq!(engine.commit(&kaifa), "");
    assert_eq!(engine.composition().text(), "zhe");

    engine.set_input("kaif");
    assert_eq!(engine.commit(&kaifa), "开发");
    assert!(engine.composition().is_empty());

    engine.set_input("xi'an");
    let xian = engine
        .query()
        .unwrap()
        .candidates
        .items
        .iter()
        .find(|c| c.text == "西安")
        .unwrap()
        .clone();
    engine.commit(&xian);
    assert!(engine.composition().is_empty());
}

#[test]
fn take_raw_returns_pinyin_and_clears() {
    let mut engine = engine();
    engine.set_input("kaifa");
    assert_eq!(engine.take_raw(), "kaifa");
    assert!(engine.composition().is_empty());
}

#[test]
fn choice_key_strips_separators_and_clamps() {
    assert_eq!(choice_key("kai'fa", 6), "kaifa");
    assert_eq!(choice_key("kai'fa", 3), "kai");
    assert_eq!(choice_key("ba", 10), "ba");
}

#[test]
fn sentence_conversion_leads_when_input_spans_several_words() {
    // 想开发：SAMPLE 里没有整词，最优路径是 想 + 开发
    let all = texts("xiangkaifa");
    assert_eq!(all[0], "想开发");
    let mut engine = engine();
    engine.set_input("xiangkaifa");
    let query = engine.query().unwrap();
    let sentence = query.candidates.items[0].clone();
    assert_eq!(sentence.kind, CandidateKind::Sentence);
    assert_eq!(sentence.syllables, ["xiang", "kai", "fa"]);
    assert_eq!(engine.commit(&sentence), "想开发");
    assert!(engine.composition().is_empty());

    // 整段本身是一个词：不出整句
    let all = texts("kaifa");
    assert_eq!(all[0], "开发");
    assert_eq!(all.iter().filter(|t| *t == "开发").count(), 1);

    // 末尾落单的声母也参与整句：xiangkaif → 想开放（f 当前缀，fang / fa 里词频高的 开放 胜出）
    let all = texts("xiangkaif");
    assert_eq!(all[0], "想开放");
}

#[test]
fn trailing_initial_sentence_yields_to_a_word_covering_the_whole_input() {
    // 单字组句「后悬空」词频远高于低频整词「候选框」，落单 k 进词图后整句本来会赢
    let dict = "后\thou\t900000\n悬\txuan\t900000\n空\tkong\t900000\n\
        候\thou\t100\n选\txuan\t100\n框\tkuang\t100\n候选框\thou xuan kuang\t500\n";
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());
    engine.set_input("houxuank");
    let items = engine.query().unwrap().candidates.items;
    // 词库整词逐音节对上全部输入（末位 kuang 按前缀 k 命中），整句不插队
    assert_eq!(items[0].text, "候选框");
    assert!(items.iter().all(|c| c.kind != CandidateKind::Sentence));

    // 两音节同样：zaiw → 在外（zai wai），不让整句「在我」（zai wo）
    let dict = "在\tzai\t900000\n我\two\t900000\n外\twai\t100\n在外\tzai wai\t500\n";
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());
    engine.set_input("zaiw");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "在外");
    assert!(items.iter().all(|c| c.kind != CandidateKind::Sentence));

    // 对照：没有整词覆盖全部输入时，落单声母的整句照常给出
    let dict = "后\thou\t900000\n悬\txuan\t900000\n空\tkong\t900000\n\
        候\thou\t100\n选\txuan\t100\n框\tkuang\t100\n";
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());
    engine.set_input("houxuank");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "后悬空");
    assert_eq!(items[0].kind, CandidateKind::Sentence);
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
fn ng_alone_gives_en_interjection_first_in_full_pinyin() {
    let mut engine = engine();
    engine.set_input("ng");
    let query = engine.query().unwrap();
    let first = query.candidates.items[0].clone();
    assert_eq!(first.text, "嗯");
    engine.commit(&first);
    assert!(engine.composition().is_empty());

    engine.set_input("ngh");
    assert!(texts_of(&engine).iter().all(|t| t != "嗯"));

    // hng 只有 哼；hm 还是 好吗 一类的简拼，噷 排第二
    engine.set_input("hng");
    assert_eq!(texts_of(&engine)[0], "哼");
    engine.set_input("hm");
    assert!(
        texts_of(&engine)
            .iter()
            .position(|t| t == "噷")
            .is_some_and(|at| at <= 1)
    );
}

#[test]
fn shuangpin_ng_offers_en_second_after_neng() {
    // #880：小鹤里 ng 是 neng，能 留在第一，嗯 跟在后面；双拼的 hm / hng 是别的音，不给叹词
    let dictionary = Dictionary::parse("能\tneng\t90000\n").unwrap();
    let mut engine = Engine::new(dictionary);
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_input("ng");
    let texts = texts_of(&engine);
    assert_eq!(texts[0], "能");
    assert_eq!(texts[1], "嗯");
    engine.set_input("hm");
    assert!(texts_of(&engine).iter().all(|t| t != "噷"));
}

#[test]
fn shift_letters_join_the_buffer_only_when_configured() {
    let dictionary = Dictionary::parse("C盘\tc pan\t8000\n磁盘\tci pan\t249\n").unwrap();
    let mut engine = Engine::new(dictionary);
    let type_cpan = |engine: &mut Engine| {
        // 中文模式下按住 Shift 敲 C，再打 pan
        engine.push('C');
        for c in "pan".chars() {
            engine.push(c);
        }
    };

    // 缺省 `shift_letter = "passthrough"`：壳直接把大写字母交给应用，这一路本来就不会走到；
    // 万一走到也不该被当成拼音去匹配（所以「C盘」出不来）
    type_cpan(&mut engine);
    assert_ne!(engine.query().unwrap().candidates.items[0].text, "C盘");
    engine.clear();

    // 开了 compose：按小写参与匹配，拼音行按敲的样子显示，回车原样上屏时保留大写
    engine.set_shift_letter_compose(true);
    type_cpan(&mut engine);
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "C盘");
    assert_eq!(query.marked_text(), "C'pan");
    assert_eq!(engine.take_raw(), "Cpan");
    assert!(engine.composition().is_empty());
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

/// 只认句首的 开发 与 开发 → 先 的假模型：让两词路径压过整段的词。
struct XianModel;

impl LanguageModel for XianModel {
    fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
        match (previous, word) {
            (None, "开发") => Some(-1.0),
            (Some("开发"), "先") => Some(-0.5),
            _ => None,
        }
    }
}

#[test]
fn a_word_spelling_the_sentence_keeps_its_rank_unless_its_reading_differs() {
    // 词级排序里 开发线 在 开发先 前面；整句转换读出的是 开发 + 先，与词 开发先 同文本同读音：不重复插，词留在原位
    let sample = format!("{SAMPLE}开发线\tkai fa xian\t5000\n开发先\tkai fa xian\t1\n");
    let mut engine =
        Engine::new(Dictionary::parse(&sample).unwrap()).with_language_model(Box::new(XianModel));
    engine.set_input("kaifaxian");
    let all = texts_of(&engine);
    assert_eq!(&all[..2], ["开发线", "开发先"]);
    assert_eq!(all.iter().filter(|t| *t == "开发先").count(), 1);

    // 同文本的词是按别的读音（xiang，靠模糊音 an-ang 对上）收的：那条错读音的词让位，整句以正确读音排最前
    let sample = format!("{SAMPLE}开发线\tkai fa xian\t5000\n开发先\tkai fa xiang\t1\n");
    let mut engine =
        Engine::new(Dictionary::parse(&sample).unwrap()).with_language_model(Box::new(XianModel));
    engine.set_fuzzy(FuzzyRules {
        an_ang: true,
        ..FuzzyRules::default()
    });
    engine.set_input("kaifaxian");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "开发先");
    assert_eq!(items[0].kind, CandidateKind::Sentence);
    assert_eq!(items[0].syllables, ["kai", "fa", "xian"]);
    assert_eq!(items.iter().filter(|c| c.text == "开发先").count(), 1);
}

#[test]
fn option_backspace_deletes_a_syllable_and_command_backspace_deletes_to_the_start() {
    let mut engine = engine();
    // 全拼：删最优切分的最后一个音节；`'` 连同前面的音节一起删；切不动的尾巴整个删
    engine.set_input("kaifaxian");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "kaifa");
    engine.set_input("kai'fa'");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "kai'");
    engine.set_input("kaifv");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "kaif");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "kai");
    // 光标停在中间：只动光标前的
    engine.set_input("kaifaxian");
    for _ in 0..4 {
        engine.move_cursor_left();
    }
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "kaixian");
    assert_eq!(engine.composition().cursor(), 3);
    assert!(engine.delete_to_start());
    assert_eq!(engine.composition().text(), "xian");
    assert_eq!(engine.composition().cursor(), 0);
    assert!(!engine.delete_syllable_backward());
    assert!(!engine.delete_to_start());
    // 英文直输段：字母一段一段删，标点一次一个
    engine.set_input("hello,world");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "hello,");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "hello");
    // 双拼：两键一音节，落单的一键单删
    let mut engine = xiaohe();
    engine.set_input("kdfah");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "kdfa");
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "kd");
}

#[test]
fn option_arrows_move_the_cursor_by_syllable() {
    let mut engine = engine();
    // 光标在末尾发现前面错了：⌥← 两下跳到第二个音节后面，⌥⌫ 删掉它，重敲，⌘→ 回末尾
    engine.set_input("kaifa'xian'xia");
    assert!(engine.move_cursor_syllable_left());
    assert_eq!(engine.composition().cursor(), "kaifa'xian'".len());
    assert!(engine.move_cursor_syllable_left());
    assert_eq!(engine.composition().cursor(), "kaifa'".len());
    assert!(engine.move_cursor_syllable_left());
    assert_eq!(engine.composition().cursor(), "kai".len());
    assert!(engine.delete_syllable_backward());
    assert_eq!(engine.composition().text(), "fa'xian'xia");
    engine.push('x');
    engine.push('i');
    assert_eq!(engine.composition().text(), "xifa'xian'xia");
    // ⌥→：从 xi| 起跳过一个音节到 xifa|，再跳先越过 `'` 再过一个音节
    assert!(engine.move_cursor_syllable_right());
    assert_eq!(engine.composition().cursor(), "xifa".len());
    assert!(engine.move_cursor_syllable_right());
    assert_eq!(engine.composition().cursor(), "xifa'xian".len());
    assert!(engine.move_cursor_syllable_right());
    assert_eq!(engine.composition().cursor(), "xifa'xian'xia".len());
    assert!(!engine.move_cursor_syllable_right());
    engine.move_cursor_home();
    assert!(!engine.move_cursor_syllable_left());
    // 直输段按字母段跳
    engine.set_input("hello,world");
    assert!(engine.move_cursor_syllable_left());
    assert_eq!(engine.composition().cursor(), "hello,".len());
    engine.move_cursor_home();
    assert!(engine.move_cursor_syllable_right());
    assert_eq!(engine.composition().cursor(), "hello".len());
}

#[test]
fn committing_the_rest_after_a_separator_split_consumes_it() {
    // `shan'gou` 先选 闪，剩下 `'gou`；再选 购 要把它吃完，不能一直留着让空格反复上屏 购（#669）
    let dictionary = "闪\tshan\t9000\n山沟\tshan gou\t8000\n购\tgou\t9000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_input("shan'gou");
    for (text, committed) in [("闪", ""), ("购", "闪购")] {
        let candidate = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == text)
            .unwrap();
        assert_eq!(engine.commit(&candidate), committed);
    }
    assert!(engine.composition().is_empty());
}

#[test]
fn completions_stay_in_front_while_the_last_syllable_is_still_being_typed() {
    // `jixub` 的 b 还没打完：补全正是用户要往下打的，不限条数，也不把单字提前
    let dictionary = concat!(
        "继续\tji xu\t9000\n继续保留\tji xu bao liu\t900\n继续秉承\tji xu bing cheng\t800\n",
        "继续北上\tji xu bei shang\t700\n继续奔跑\tji xu ben pao\t600\n及\tji\t9000\n",
    );
    let all = texts_in(dictionary, "jixub");
    for completion in ["继续保留", "继续秉承", "继续北上", "继续奔跑"] {
        assert!(
            position(&all, completion) < position(&all, "继续"),
            "{all:?}"
        );
    }
    assert!(position(&all, "继续") < position(&all, "及"), "{all:?}");
}

#[test]
fn split_readings_keep_their_place_when_no_word_reads_as_typed() {
    // `wodei` 想打 我的（口语 dei）：`wo dei` 读不出词，`wo d… ei` 的前缀 我的 正是要的，不往后放
    let dictionary = "我的\two de\t9000\n我带\two dai\t800\n我\two\t9000\n沃\two\t100\n";
    let all = texts_in(dictionary, "wodei");
    assert_eq!(all[0], "我的");
    assert!(position(&all, "我") < position(&all, "沃"), "{all:?}");
}

#[test]
fn split_readings_far_from_the_typed_pinyin_come_after_every_single_char() {
    // #854：`nihao` 读成 `ni h… ao` 捞出的 你会、霓虹 读音对不上，排在首音节全部单字之后；
    // 只差一个字母的（你喝 nihe）留在单字中间当敲错的兜底
    let mut dictionary = String::from(concat!(
        "你好\tni hao\t9000\n你会\tni hui\t9000\n",
        "霓虹\tni hong\t8000\n你喝\tni he\t100\n",
    ));
    for (i, c) in "你尼妮拟泥倪逆腻呢霓匿溺昵".chars().enumerate() {
        dictionary.push_str(&format!("{c}\tni\t{}\n", 9000 - i));
    }
    let all = texts_in(&dictionary, "nihao");
    assert_eq!(all[0], "你好");
    assert!(position(&all, "你喝") < position(&all, "霓"), "{all:?}");
    for far in ["你会", "霓虹"] {
        assert!(position(&all, "昵") < position(&all, far), "{all:?}");
    }
}

#[test]
fn an_abbreviation_with_thousands_of_words_still_offers_the_first_initials_chars() {
    // `ss` 读得出的两字词多到预选装不下时，首音节的单字仍在几个词之后出现，不被一起砍掉
    let mut dictionary = String::from("是\tshi\t9000\n说\tshuo\t8000\n");
    for n in 0..3000 {
        dictionary.push_str(&format!("森森{n}\tsen sen\t{}\n", 9000 - n % 100));
    }
    let all = texts_in(&dictionary, "ss");
    assert!(all.iter().any(|t| t == "是"), "{all:?}");
}

#[test]
fn many_whole_words_still_leave_room_for_single_chars() {
    // `zhiyi` 读得出五十多个整词：前 6 个之后先给首音节的单字，再接其余整词
    let mut dictionary = String::from("知\tzhi\t100\n");
    for (i, c) in "一二三四五六七八九十百千万亿".chars().enumerate() {
        dictionary.push_str(&format!("之{c}\tzhi yi\t{}\n", 9000 - i));
    }
    let all = texts_in(&dictionary, "zhiyi");
    let first_char = position(&all, "知");
    assert_eq!(first_char, 6, "{all:?}");
    assert!(
        all[first_char + 1..].iter().any(|t| t.starts_with('之')),
        "{all:?}"
    );
}

#[test]
fn abbreviation_reading_c_h_as_two_initials_commits_every_key() {
    // #870：`ljchlsg` 的 `ch` 是 成、灰 两个声母，不能当 成 一个音节吃掉而剩下 `lsg`
    let dictionary =
        Dictionary::parse("蜡炬成灰泪始干\tla ju cheng hui lei shi gan\t100\n").unwrap();
    let mut engine = Engine::new(dictionary);
    engine.set_input("ljchlsg");
    let idiom = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "蜡炬成灰泪始干")
        .unwrap();
    assert_eq!(engine.commit(&idiom), "蜡炬成灰泪始干");
    assert!(engine.composition().is_empty());
}

/// 零声母简拼：`a` / `e` / `o` 开头的音节可以用韵头的单韵母代表一个键。
///
/// 标准简拼规则「零声母的用韵头的单韵母代表，`a` 代表 a、ai、an、ang、ao」。
/// 少了这条，`aquan` 只能切出 `a` + `quan`（啊全），切不出 `an` + `quan`（安全）。
#[test]
fn zero_initial_single_key_stands_for_a_syllable() {
    let _abbreviation = Abbreviation::on();
    // 词频按真实相对关系写：「安全」远高于「啊全」，所以它该是首选
    let dictionary = concat!(
        "安全\tan quan\t9000\n",
        "啊全\ta quan\t300\n",
        "爱情\tai qing\t8000\n",
        "安稳\tan wen\t6000\n",
        "昂扬\tang yang\t5000\n",
        "额外\te wai\t6000\n",
        "恩爱\ten ai\t4000\n",
        "偶尔\tou er\t5000\n",
        "耳朵\ter duo\t6000\n",
        "欧洲\tou zhou\t6000\n",
        "偶然\tou ran\t6000\n",
        "奥秘\tao mi\t5000\n",
        "啊\ta\t2000\n",
        "阿\ta\t1900\n",
        "爱\tai\t3000\n",
        "安\tan\t3000\n",
        "昂\tang\t2000\n",
        "奥\tao\t2500\n",
        "哦\to\t2000\n",
        "俄\te\t2000\n",
    );

    // `a` 当 `an`：`aquan` 该出「安全」，而且排在「啊全」前面
    let aq = texts_in(dictionary, "aquan");
    assert_eq!(aq[0], "安全", "aquan = {aq:?}");
    assert!(
        aq.iter().position(|w| w == "啊全") > Some(0),
        "安全该排在啊全前面: {aq:?}"
    );

    // `aqvan`：v 当 ü，`qvan` 归一成 `quan`
    assert_eq!(texts_in(dictionary, "aqvan")[0], "安全");

    // 三族各来一个
    assert!(texts_in(dictionary, "aq").contains(&"爱情".to_owned()));
    assert!(texts_in(dictionary, "aw").contains(&"安稳".to_owned()));
    assert!(texts_in(dictionary, "ay").contains(&"昂扬".to_owned()));
    assert!(texts_in(dictionary, "ew").contains(&"额外".to_owned()));
    assert!(texts_in(dictionary, "ea").contains(&"恩爱".to_owned()));
    assert!(texts_in(dictionary, "ed").contains(&"耳朵".to_owned()));
    assert!(texts_in(dictionary, "oz").contains(&"欧洲".to_owned()));
    assert!(texts_in(dictionary, "or").contains(&"偶然".to_owned()));

    // `ao` / `ou` 整段就是音节本身（`ao` + `m`、`ou` + `e`），不是切成两个单字母
    assert!(texts_in(dictionary, "aom").contains(&"奥秘".to_owned()));
    assert!(texts_in(dictionary, "oe").contains(&"偶尔".to_owned()));
}

/// 词尾的单字母不展开成零声母音节。
///
/// `xia` 的 `a` 就是「啊」，不该额外产 `xi` + `a(an)` = `xian` 把「先 / 想」挤出首位。
#[test]
fn trailing_single_letter_is_not_expanded() {
    let _abbreviation = Abbreviation::on();
    let dictionary = concat!(
        "下\txia\t9000\n",
        "先\txian\t8000\n",
        "想\txiang\t7000\n",
        "啊\ta\t2000\n",
    );
    // `xia` 只该按 `xia` 一个音节读：下 / 先 / 想 都在，且「下」在前
    let all = texts_in(dictionary, "xia");
    assert_eq!(all[0], "下", "{all:?}");
    assert!(all.contains(&"先".to_owned()), "{all:?}");
}

/// 零声母简拼只作用于全拼。
///
/// 双拼下 `a` 是「啊」那个键、`q` 是 `iu` 之类的韵母键，小鹤的 `an` 是 `j`；
/// 把 `a` 当成「an / ai / ang」的简拼会把正常的双拼串读错。
/// 注音同理（键位完全另一套）。
#[test]
fn zero_initial_abbreviation_does_not_touch_shuangpin_or_zhuyin() {
    let _abbreviation = Abbreviation::on();
    // 小鹤双拼：`an` 的键是 `j`，`quan` 是 `qm`。`aj` 是 a + an 两键，合法。
    // 全拼的零声母简拼会给 `a` 加上 implied（ai / an / ang / ao），双拼下不该有。
    let mut xiaohe = xiaohe();
    xiaohe.set_input("aj");
    let shuangpin = xiaohe.query().unwrap();
    // 双拼解出的音节不会出现 `an` / `ang` 这种由单键 `a` 代表的东西
    for segmentation in &shuangpin.segmentations {
        for syllable in &segmentation.syllables {
            assert!(
                syllable.implied.is_none(),
                "双拼里不该出现零声母简拼的 implied：{:?}",
                segmentation
            );
        }
    }

    // 注音：键位是 ㄅㄆㄇ 那一套，`a` 根本不是合法键位，同样不产生 implied
    let mut zhuyin_mode = engine();
    zhuyin_mode.set_zhuyin_mode(true);
    zhuyin_mode.set_input("j4"); // ㄨˋ → wu
    if let Ok(query) = zhuyin_mode.query() {
        for segmentation in &query.segmentations {
            for syllable in &segmentation.syllables {
                assert!(
                    syllable.implied.is_none(),
                    "注音里不该出现零声母简拼的 implied：{:?}",
                    segmentation
                );
            }
        }
    }
}

/// 全拼下才会产生 implied —— 与上一条对照。
#[test]
fn zero_initial_abbreviation_applies_to_full_pinyin_only() {
    let _abbreviation = Abbreviation::on();
    let mut engine = engine();
    engine.set_input("aquan");
    let query = engine.query().unwrap();
    let has_implied = query.segmentations.iter().any(|segmentation| {
        segmentation
            .syllables
            .iter()
            .any(|syllable| syllable.implied.is_some())
    });
    assert!(has_implied, "全拼下 aquan 该有一条切分带 implied");
}

/// 整段全拼切得通时，简写切分不带头的词不能把它挤下去。
///
/// 评审给的那几条里最典型的是 `rengemianju`：`e` 本来就切得通（`e mian ju`），
/// 又额外产一条 `e` 当 `eng` 的简写切分，两条一样长一起进候选，词频就把「人格面具」
/// 挤成了「仍恩面具」。现在简写切分排在同长度的完整切分后面。
#[test]
fn a_full_pinyin_segmentation_outranks_an_equal_length_abbreviation() {
    let _abbreviation = Abbreviation::on();
    let dictionary = concat!(
        "人格面具\treng e mian ju\t9000\n",
        "仍恩面具\treng en mian ju\t1000\n",
    );
    let words = texts_in(dictionary, "rengemianju");
    assert_eq!(words[0], "人格面具", "rengemianju = {words:?}");
}

/// `a` 后面接不上完整音节时才当成零声母简写（`aquan`），接得上就照全拼读。
///
/// `xia` 的 `a` 是「啊」本身，不该再产一条 `a` 当 `an` 的切分把「先 / 想」挤上去；
/// `aquan` 里 `a` 后面是 `q`，完整音节走不通，才落到简写那条路。
#[test]
fn a_letter_that_is_already_that_syllable_is_not_treated_as_an_abbreviation() {
    let _abbreviation = Abbreviation::on();
    let dictionary = concat!("啊\ta\t2000\n", "安\tan\t6000\n", "全\tquan\t5000\n",);
    // `a` 就是 `a` 这个音节，不该被标成 implied
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_input("aquan");
    let query = engine.query().unwrap();
    let plain_a = query.segmentations.iter().any(|segmentation| {
        segmentation
            .syllables
            .first()
            .is_some_and(|first| first.text == "a" && first.implied.is_none())
    });
    assert!(
        plain_a,
        "aquan 该有一条把 a 当 a 本身的切分：{:?}",
        query.segmentations
    );
}

/// 开关缺省关：没打开时 `aquan` 与不带这个功能时完全一样（啊全，不是安全）。
#[test]
fn zero_initial_abbreviation_is_off_by_default() {
    let dictionary = concat!("安全\tan quan\t9000\n", "啊全\ta quan\t300\n");
    let words = texts_in(dictionary, "aquan");
    assert_eq!(words[0], "啊全", "缺省关时按原样切：{words:?}");
    assert!(!words.contains(&"安全".to_owned()), "{words:?}");
}

/// 用户自己用隔音符封出来的那一段也能当零声母简写：`e'liao` 的 `e` 是 `er`（饵料）。
///
/// 这时不给整句候选 —— 简写本来就是「要一个词」，用 `e` 拼整句净出「嗯聊」这类东西，
/// 还会把 饵料 挤到第二。
#[test]
fn a_separated_single_letter_is_read_as_its_zero_initial_syllable() {
    let _abbreviation = Abbreviation::on();
    let dictionary = concat!(
        "饵料\ter liao\t6000\n",
        "饿殍\te piao\t500\n",
        "嗯\ten\t8000\n",
        "聊\tliao\t9000\n",
        "而\ter\t7000\n",
    );
    let words = texts_in(dictionary, "e'liao");
    assert_eq!(words[0], "饵料", "e'liao = {words:?}");
    // 整句「嗯聊」不该出现
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_input("e'liao");
    let all: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert!(
        !all.contains(&"嗯聊".to_owned()),
        "简写输入不给整句：{all:?}"
    );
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

#[test]
fn pure_abbreviation_digraph_initials_compete_fairly_with_split_initials() {
    // 纯简拼里 zh / ch / sh 与 z+h / c+h / s+h 都是纯声母切分，不拿音节数硬压词频
    let dict = concat!(
        "是\tshi\t90000\n",
        "上海\tshang hai\t60000\n",
        "生僻\tsheng pi\t10\n",
        "眎\tshi\t5\n",
        "什么时候\tshen me shi hou\t80000\n",
        "什么事\tshen me shi\t50000\n",
        "不在乎\tbu zai hu\t70000\n",
        "不着\tbu zhao\t30000\n",
    );
    let all = texts_in(dict, "sh");
    assert_eq!(all[0], "是", "{all:?}");
    assert!(
        position(&all, "上海") < position(&all, "眎"),
        "高频双字词 上海 应排在生僻单字 眎 前面：{all:?}"
    );
    assert_eq!(texts_in(dict, "smsh")[0], "什么时候");
    assert_eq!(texts_in(dict, "bzh")[0], "不在乎");
}

#[test]
fn pure_abbreviation_sentence_splits_digraph_initials_via_lattice_and_consumes_all_keys() {
    // wxqsh 既可读成 w x q sh，也可拆成 w x q s h（我想去上海）；整句经 DAG 搜索且上屏消耗全部按键
    let dict = concat!(
        "我想\two xiang\t90000\n",
        "去\tqu\t80000\n",
        "上海\tshang hai\t85000\n",
        "其实\tqi shi\t40000\n",
        "我\two\t95000\n",
        "想\txiang\t50000\n",
        "上\tshang\t60000\n",
        "海\thai\t30000\n",
    );
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());
    engine.set_input("wxqsh");
    let query = engine.query().unwrap();
    let candidate = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "我想去上海")
        .cloned()
        .expect("wxqsh 应产出整句 我想去上海");
    assert_eq!(candidate.kind, CandidateKind::Sentence);
    assert_eq!(engine.commit(&candidate), "我想去上海");
    assert!(engine.composition().is_empty());
}

#[test]
fn half_typed_mixed_abbreviation_word_is_not_overridden_by_all_single_char_sentence() {
    // `bzhida` 差最后一字母 `o`，词级已按末音节前缀命中主词库整词 不知道，
    // 整句只凑得出全单字碎片（北 + 至 + 大）时不应抢到 不知道 前面
    let dict = concat!(
        "不知道\tbu zhi dao\t900000\n",
        "北\tbei\t500000\n",
        "至\tzhi\t400000\n",
        "大\tda\t800000\n",
    );
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());
    engine.set_spelling_correction(false);
    engine.set_input("bzhida");
    let all = texts_of(&engine);
    assert_eq!(all[0], "不知道", "{all:?}");
    assert!(
        !all.contains(&"北至大".to_owned()),
        "全单字碎片不应压过词级整词：{all:?}"
    );
}
