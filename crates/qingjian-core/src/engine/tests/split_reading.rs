//! 拆开完整音节的读法：短前缀与次优切分的短首音节单字不借选词记录抢到前面。

use super::lookup::position;
use super::*;

#[test]
fn split_prefixes_with_short_key_choice_history_do_not_hijack_full_or_partial_pinyin() {
    // `gongfang` 与半打完的 `gongf` 都有把 `gong` 拆碎的切分（`g… o n… g… fang` / `g… o n… g… f…`）；
    // 平时在 `g` 下选过 个/给、在 `go` 下选过 乖哦，不应让它们挤进首页或压过补充词库整词 功放
    let main_dict = concat!(
        "工坊\tgong fang\t50000\n",
        "攻防\tgong fang\t40000\n",
        "工房\tgong fang\t30000\n",
        "公方\tgong fang\t20000\n",
        "公房\tgong fang\t10000\n",
        "功夫\tgong fu\t60000\n",
        "共\tgong\t90000\n",
        "公\tgong\t80000\n",
        "工\tgong\t70000\n",
        "乖哦\tguai o\t500\n",
        "个\tge\t900000\n",
        "给\tgei\t800000\n",
    );
    let general_dict = "功放\tgong fang\t15000\n";
    let mut learner = CountingLearner(HashMap::new());
    for _ in 0..5 {
        learner.record_choice("g", "ge", "个");
        learner.record_choice("g", "gei", "给");
        learner.record_choice("go", "guai o", "乖哦");
    }
    let mut general = Dictionary::parse(general_dict).unwrap();
    general.set_secondary(true);
    let mut engine =
        Engine::new(Dictionary::parse(main_dict).unwrap()).with_learner(Box::new(learner));
    engine.set_extra_dictionaries(vec![general]);

    engine.set_input("gongfang");
    let full = texts_of(&engine);
    assert_eq!(
        &full[..9],
        [
            "工坊", "攻防", "工房", "公方", "公房", "功放", "共", "公", "工"
        ],
        "gongfang 首页不应混入拆读前缀 乖哦/个/给：{full:?}"
    );

    engine.set_input("gongf");
    let partial = texts_of(&engine);
    assert!(
        position(&partial, "功夫") < position(&partial, "共"),
        "gongf 整词应排在首音节单字前：{partial:?}"
    );
    for noise in ["乖哦", "个", "给"] {
        if let Some(at) = partial.iter().position(|t| t == noise) {
            assert!(
                at > position(&partial, "工"),
                "gongf 拆读前缀 {noise} 不应排在首音节单字之前：{partial:?}"
            );
        }
    }
}

#[test]
fn alternate_shorter_first_syllable_single_char_stays_behind_primary_words_and_chars() {
    // `fangan`（`fang an | fan gan`）与 `xianfang`（`xian fang | xi an fang`）：
    // 次优完整切分里的短首音节单字（`fan` 凡/反、`xi` 西）即使有选词历史，也不能挤占词位或排在主首音节单字前
    let dict = concat!(
        "方案\tfang an\t90000\n",
        "反感\tfan gan\t50000\n",
        "方\tfang\t80000\n",
        "放\tfang\t70000\n",
        "反\tfan\t85000\n",
        "凡\tfan\t60000\n",
        "现房\txian fang\t40000\n",
        "先\txian\t90000\n",
        "现\txian\t80000\n",
        "西\txi\t95000\n",
    );
    let mut learner = CountingLearner(HashMap::new());
    for _ in 0..5 {
        learner.record_choice("fan", "fan", "反");
        learner.record_choice("xi", "xi", "西");
    }
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap()).with_learner(Box::new(learner));

    engine.set_input("fangan");
    let fangan = texts_of(&engine);
    assert_eq!(&fangan[..4], ["方案", "反感", "方", "放"], "{fangan:?}");
    assert!(
        position(&fangan, "放") < position(&fangan, "反"),
        "{fangan:?}"
    );
    assert!(
        position(&fangan, "放") < position(&fangan, "凡"),
        "{fangan:?}"
    );

    engine.set_input("xianfang");
    let xianfang = texts_of(&engine);
    assert_eq!(&xianfang[..3], ["现房", "先", "现"], "{xianfang:?}");
    assert!(
        position(&xianfang, "现") < position(&xianfang, "西"),
        "{xianfang:?}"
    );
}

#[test]
fn split_prefix_keeps_choice_history_when_no_word_covers_the_input() {
    // 没有不拆音节、盖住整段的词时，拆开的读法本来就当词排：在 `g` 下选过的 个 照样凭记录排到 给 前面
    let dict = concat!(
        "共\tgong\t90000\n",
        "公\tgong\t80000\n",
        "发\tfa\t70000\n",
        "个\tge\t900\n",
        "给\tgei\t9000\n",
    );
    let mut fresh = Engine::new(Dictionary::parse(dict).unwrap());
    fresh.set_input("gongfa");
    let before = texts_of(&fresh);
    assert!(
        position(&before, "给") < position(&before, "个"),
        "{before:?}"
    );

    let mut learner = CountingLearner(HashMap::new());
    for _ in 0..5 {
        learner.record_choice("g", "ge", "个");
    }
    let mut learned = Engine::new(Dictionary::parse(dict).unwrap()).with_learner(Box::new(learner));
    learned.set_input("gongfa");
    let after = texts_of(&learned);
    assert!(position(&after, "个") < position(&after, "给"), "{after:?}");
}

#[test]
fn a_word_inside_the_first_syllable_does_not_carry_its_choice_history_over() {
    // `jietu` 也切得成 `ji e tu`：在 `jie` 下选过的 饥饿 用不上后面的 `tu`，不排到读音正好对上的 捷途
    // （补充词库，自己没有选词记录）前面；单敲 `jie` 时记录照常生效
    let main_dict = concat!(
        "截图\tjie tu\t50000\n",
        "饥饿\tji e\t1500\n",
        "接\tjie\t90000\n",
        "姐\tjie\t80000\n",
    );
    let mut learner = CountingLearner(HashMap::new());
    for _ in 0..5 {
        learner.record_choice("jie", "ji e", "饥饿");
    }
    let mut general = Dictionary::parse("捷途\tjie tu\t100\n").unwrap();
    general.set_secondary(true);
    let mut engine =
        Engine::new(Dictionary::parse(main_dict).unwrap()).with_learner(Box::new(learner));
    engine.set_extra_dictionaries(vec![general]);

    engine.set_input("jietu");
    let jietu = texts_of(&engine);
    assert_eq!(&jietu[..2], ["截图", "捷途"], "{jietu:?}");
    assert!(jietu.iter().any(|t| t == "饥饿"), "{jietu:?}");

    engine.set_input("jie");
    let jie = texts_of(&engine);
    assert_eq!(jie[0], "饥饿", "{jie:?}");
}

#[test]
fn unworded_full_pinyin_keeps_single_chars_continuous_and_consumes_first_syllable() {
    // 无原样整词、超过 9 个首音节单字、多个高频拆读前缀（#1392 `yanpai` 模型）：
    // 远离输入的拆读前缀（`y… an` 议案/延安、`ya n…` 亚诺）不打断单字，多余的近似前缀（眼皮/眼泡）等头一批单字出完，
    // 都仍可翻页访问；选中首音节单字「验」后仅剩 `pai`，可继续选「牌」。
    let mut dict = String::from(concat!(
        "研判\tyan pan\t90000\n",
        "眼皮\tyan pi\t85000\n",
        "眼泡\tyan pao\t80000\n",
        "赝品\tyan pin\t75000\n",
        "议案\tyi an\t95000\n",
        "延安\tyan an\t92000\n",
        "亚诺\tya nuo\t70000\n",
        "牌\tpai\t9000\n",
    ));
    let chars = [
        "严", "颜", "演", "燕", "言", "眼", "沿", "研", "烟", "岩", "盐", "验",
    ];
    for (i, ch) in chars.iter().enumerate() {
        dict.push_str(&format!("{ch}\tyan\t{}\n", 50000 - i * 1000));
    }
    let mut engine = Engine::new(Dictionary::parse(&dict).unwrap());
    engine.set_input("yanpai");
    let query = engine.query().unwrap();
    let texts: Vec<String> = query
        .candidates
        .items
        .iter()
        .map(|c| c.text.clone())
        .collect();
    // 最多 1 个近似拆读兜底（研判）在单字之前；头一批首音节单字连续，其后至多 3 条近似拆读，远的排在全部单字之后
    assert!(
        position(&texts, "研判") < position(&texts, "严"),
        "{texts:?}"
    );
    let first_single = position(&texts, "严");
    let lead = crate::ranking::SINGLE_CHARS_BEFORE_SPLIT;
    assert_eq!(
        &texts[first_single..first_single + lead],
        &chars[..lead],
        "{texts:?}"
    );
    let last_single = position(&texts, "验");
    let between = last_single - first_single + 1 - chars.len();
    assert!(
        between <= crate::ranking::SPLIT_READINGS_BEFORE_SINGLES,
        "{texts:?}"
    );
    assert!(position(&texts, "眼皮") < last_single, "{texts:?}");
    for split_word in ["议案", "延安", "亚诺"] {
        assert!(
            position(&texts, split_word) > last_single,
            "{split_word} 应排在首音节全部单字之后：{texts:?}"
        );
    }
    let yan = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "验")
        .unwrap()
        .clone();
    assert_eq!(engine.commit(&yan), "");
    assert_eq!(engine.composition().text(), "pai");
    let rest_query = engine.query().unwrap();
    let pai = rest_query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "牌")
        .unwrap()
        .clone();
    assert_eq!(engine.commit(&pai), "验牌");
    assert!(engine.composition().is_empty());
}

#[test]
fn unworded_input_with_clean_prefix_ranks_it_ahead_of_split_prefix_and_keeps_tail() {
    // `qianliangye` 模型：无整词但存在可靠原样多字前缀「前两」，拆读前缀「前两月」不能越过「前两」或单字；
    // 选中「前两」后缓冲区仅剩 `ye`。
    let dict = concat!(
        "前两月\tqian liang yue\t50000\n",
        "前两\tqian liang\t30000\n",
        "前\tqian\t90000\n",
        "钱\tqian\t80000\n",
        "页\tye\t5000\n",
    );
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());
    engine.set_input("qianliangye");
    let query = engine.query().unwrap();
    let texts: Vec<String> = query
        .candidates
        .items
        .iter()
        .map(|c| c.text.clone())
        .collect();
    assert!(
        position(&texts, "前两") < position(&texts, "前"),
        "{texts:?}"
    );
    assert!(
        position(&texts, "钱") < position(&texts, "前两月"),
        "{texts:?}"
    );
    let qianliang = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "前两")
        .unwrap()
        .clone();
    assert_eq!(engine.commit(&qianliang), "");
    assert_eq!(engine.composition().text(), "ye");
    let rest_query = engine.query().unwrap();
    let ye = rest_query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "页")
        .unwrap()
        .clone();
    assert_eq!(engine.commit(&ye), "前两页");
    assert!(engine.composition().is_empty());
}

#[test]
fn unworded_split_prefix_does_not_inherit_short_key_choice_but_keeps_whole_and_single_history() {
    // 无原样整词时，曾在 `yan` / `ya` 下选过的拆读多字前缀（议案、亚诺、补充词库词）不借短键权重越级；
    // 但在完整输入 `yanpai` 下选过的整段词（预安排）和 `yan` 下选过的首音节单字（验）仍保留学习效果。
    let main_dict = concat!(
        "预安排\tyu an pai\t2000\n",
        "研判\tyan pan\t8000\n",
        "议案\tyi an\t9000\n",
        "亚诺\tya nuo\t9000\n",
        "严\tyan\t90000\n",
        "验\tyan\t1000\n",
    );
    let mut general = Dictionary::parse("眼皮\tyan pi\t95000\n").unwrap();
    general.set_secondary(true);
    let mut learner = CountingLearner(HashMap::new());
    for _ in 0..5 {
        learner.record_choice("yan", "yi an", "议案");
        learner.record_choice("ya", "ya nuo", "亚诺");
        learner.record_choice("yanp", "yan pi", "眼皮");
        learner.record_choice("yan", "yan", "验");
        learner.record_choice("yanpai", "yu an pai", "预安排");
    }
    let mut engine =
        Engine::new(Dictionary::parse(main_dict).unwrap()).with_learner(Box::new(learner));
    engine.set_extra_dictionaries(vec![general]);
    // 关掉整句敲错边，纯测词级排序的短键学习权重隔离（`yanp` 选过的补充词库 `眼皮` 不得洗白 `secondary` 或越过单字）
    engine.set_spelling_correction(false);

    engine.set_input("yanpai");
    let texts = texts_of(&engine);
    // 完整输入选过的整段词留在最前，单字学习记录仍让「验」排在「严」前
    assert_eq!(texts[0], "预安排", "{texts:?}");
    assert!(position(&texts, "验") < position(&texts, "严"), "{texts:?}");
    // 短键选过的拆读前缀（含补充词库 NearWhole 的眼皮）均排在首音节单字之后
    let last_single = position(&texts, "严");
    for blocked in ["议案", "亚诺", "眼皮"] {
        assert!(
            position(&texts, blocked) > last_single,
            "{blocked} 不应借短键学习越过单字：{texts:?}"
        );
    }
}

#[test]
fn explicit_apostrophe_keeps_y_an_pai_words_while_yan_pai_isolates_split_prefixes() {
    // 显式分隔符：`yan'pai` 仍是完整切分，照常隔离 `y… an` 拆读前缀；
    // 用户主动敲 `y'an'pai` 时 `clean == false`，`y… an` 词正常排在前面。
    let dict = concat!(
        "议案\tyi an\t90000\n",
        "延安\tyan an\t80000\n",
        "严\tyan\t50000\n",
        "验\tyan\t40000\n",
        "有\tyou\t90000\n",
    );
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap());

    engine.set_input("yan'pai");
    let yan_pai = texts_of(&engine);
    assert!(
        position(&yan_pai, "验") < position(&yan_pai, "议案"),
        "{yan_pai:?}"
    );

    engine.set_input("y'an'pai");
    let y_an_pai = texts_of(&engine);
    assert!(
        position(&y_an_pai, "议案") < position(&y_an_pai, "有"),
        "{y_an_pai:?}"
    );
}
