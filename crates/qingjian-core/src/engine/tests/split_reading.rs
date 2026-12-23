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
