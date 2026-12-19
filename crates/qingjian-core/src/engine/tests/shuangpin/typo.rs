//! 双拼的物理邻键容错：合法但读不通的双拼串在整句词图里按邻键救回。

use super::*;

#[test]
fn shuangpin_viterbi_neighbor_typo_rescues_valid_but_nonsense_keys_and_consumes() {
    // 物理邻键误触成「合法但语义不通」的双拼串时（如小鹤 njhc = nan'hao、womg = wo'meng），
    // 整句词图通过邻键变体边救回正确整句并精确消费全部按键；
    // 单音节（2 键）不做邻键纠错，关掉拼写纠错后也停止生效。
    let dictionary = Dictionary::parse(
        "你好\tni hao\t900000\n\
         我们\two men\t900000\n\
         你\tni\t400000\n\
         好\thao\t400000\n\
         南\tnan\t100000\n\
         男\tnan\t90000\n\
         我\two\t500000\n\
         们\tmen\t400000\n\
         梦\tmeng\t80000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dictionary).with_learner(Box::new(WordLearner::default()));
    engine.set_shuangpin(Some(Scheme::Xiaohe));

    // njhc（j 邻键 i）合法解成 nan'hao，不触发断尾纠错，但词图邻键边救回「你好」
    engine.set_input("njhc");
    let query = engine.query().unwrap();
    assert!(query.correction.is_none());
    assert_eq!(
        query.candidates.items[0].text,
        "你好",
        "{:?}",
        texts_of(&engine)
    );
    let top = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&top), "你好");
    assert!(engine.composition().is_empty());

    // womg（g 邻键 f）合法解成 wo'meng，救回「我们」并吃净 4 键
    engine.set_input("womg");
    let query = engine.query().unwrap();
    assert_eq!(
        query.candidates.items[0].text,
        "我们",
        "{:?}",
        texts_of(&engine)
    );
    let top = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&top), "我们");
    assert!(engine.composition().is_empty());

    // 单音节 2 键 `nj`（nan）不展开邻键纠错，不出 `ni`（你）
    engine.set_input("nj");
    assert!(!texts_of(&engine).contains(&"你".to_owned()));

    // 关闭拼写纠错后停止生效
    engine.set_spelling_correction(false);
    engine.set_input("njhc");
    assert!(!texts_of(&engine).contains(&"你好".to_owned()));
}

#[test]
fn shuangpin_viterbi_neighbor_typo_protects_credible_as_typed_and_handles_semicolon() {
    // 1. 原样就是合理高频双拼词时（小鹤 nihv = ni'hui 你会），邻键高词频词（nihc 你好）不得劫持首位；
    // 2. 微软双拼 `;` 键与邻键 `l` 互通（情况 = q;kl，误敲 qlkl = qin'kuang 时救回「情况」并吃净 4 键）。
    let dictionary = Dictionary::parse(
        "你会\tni hui\t300000\n\
         你好\tni hao\t900000\n\
         你\tni\t400000\n\
         会\thui\t350000\n\
         好\thao\t400000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dictionary);
    engine.set_shuangpin(Some(Scheme::Xiaohe));

    engine.set_input("nihv");
    let texts = texts_of(&engine);
    assert_eq!(texts[0], "你会", "原样合理词应稳居首位：{texts:?}");

    // 微软双拼：ing 在 `;`、uang 在 `d`；`q;kd` = qing'kuang，`qlkd` = qin'kuang（l 邻键 `;`）
    let ms_dict = Dictionary::parse(
        "情况\tqing kuang\t900000\n\
         情\tqing\t100000\n\
         况\tkuang\t80000\n\
         亲\tqin\t90000\n",
    )
    .unwrap();
    let mut ms = Engine::new(ms_dict);
    ms.set_shuangpin(Some(Scheme::Microsoft));
    ms.set_input("qlkd");
    let query = ms.query().unwrap();
    assert_eq!(
        query.candidates.items[0].text,
        "情况",
        "{:?}",
        texts_of(&ms)
    );
    let top = query.candidates.items[0].clone();
    assert_eq!(ms.commit(&top), "情况");
    assert!(ms.composition().is_empty());
}
