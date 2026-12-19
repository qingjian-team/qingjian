//! 双拼简拼与双拼、简拼混输：断尾兜底与「始终允许简拼」开关。

use super::*;

#[test]
fn shuangpin_initials_accept_zero_initial_keys_but_not_pure_vowels() {
    // 零声母首键（a / e）与声母键一起按简拼读，纯元音串（ae）仍不按简拼读
    let dictionary =
        Dictionary::parse("安排\tan pai\t90000\n二号\ter hao\t80000\n安保\tan bao\t70000\n")
            .unwrap();
    let mut engine = Engine::new(dictionary);
    engine.set_shuangpin(Some(Scheme::Xiaohe));

    engine.set_input("ab");
    assert_eq!(texts_of(&engine)[0], "安保");
    engine.set_input("eh");
    assert_eq!(texts_of(&engine)[0], "二号");
    // 纯元音 `ae` 不应被当成简拼
    assert!(Scheme::Xiaohe.decode("ae").segmentation().is_none());
}

#[test]
fn shuangpin_broken_tail_rescues_abbreviated_and_hybrid_without_breaking_correction() {
    // 默认关闭「始终允许简拼」：
    // 1. 纯双拼断尾时，高质量纯简拼（vgrm → 中国人民）与混拼（jbtmtq → 今天天气）自动兜底；
    // 2. 真错键断尾（kdaf / kdfq → 开发、inhc → 你好）仍由断尾纠错救回，不被低频混拼抢走。
    let dictionary = Dictionary::parse(
        "中国人民\tzhong guo ren min\t900000\n\
         整天\tzheng tian\t50000\n\
         正\tzheng\t80000\n\
         今天天气\tjin tian tian qi\t500000\n\
         今天\tjin tian\t400000\n\
         开发\tkai fa\t900000\n\
         开发区\tkai fa qu\t60000\n\
         亏大发\tkui da fa\t1000\n\
         开\tkai\t90000\n\
         发\tfa\t90000\n\
         你\tni\t90000\n\
         好\thao\t90000\n\
         你好\tni hao\t900000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dictionary);
    engine.set_shuangpin(Some(Scheme::Xiaohe));

    // vgrm：vg=zheng + 断尾 rm → 纯简拼 zh'g'r'm 救出「中国人民」，不误纠成「整天」
    engine.set_input("vgrm");
    let query = engine.query().unwrap();
    assert!(query.correction.is_none());
    assert_eq!(query.candidates.items[0].text, "中国人民");
    let top = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&top), "中国人民");
    assert!(engine.composition().is_empty());

    // jbtmtq：jbtm=jin'tian + 断尾 tq → 混拼 jin'tian't'q 救出「今天天气」
    engine.set_input("jbtmtq");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "今天天气");
    let top = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&top), "今天天气");
    assert!(engine.composition().is_empty());

    // wwum：ww=wei + 断尾 um → 混拼 wei'sh'm「为什么」排在全简拼 w'w'sh'm「我为什么」之前
    let mut wwum_engine = Engine::new(
        Dictionary::parse(
            "为什么\twei shen me\t900000\n我为什么\two wei shen me\t50000\n未见\twei jian\t20000\n",
        )
        .unwrap(),
    );
    wwum_engine.set_shuangpin(Some(Scheme::Xiaohe));
    wwum_engine.set_input("wwum");
    let wwum_texts = texts_of(&wwum_engine);
    assert_eq!(wwum_texts[0], "为什么", "{wwum_texts:?}");

    // kdaf / kdfq / inhc：默认关闭时仍优先由断尾纠错救出「开发 / 你好」
    for (input, expected) in [("kdaf", "开发"), ("kdfq", "开发"), ("inhc", "你好")] {
        engine.set_input(input);
        let query = engine.query().unwrap();
        assert!(
            query.correction.is_some(),
            "{input} should trigger correction"
        );
        assert_eq!(query.candidates.items[0].text, expected, "{input}");
    }
}

#[test]
fn shuangpin_abbreviation_option_supports_hybrid_and_protects_pure_shuangpin() {
    // 开启 #1324「始终允许简拼」：
    // 1. 合法双拼无合理词句时（小鹤 jsji = jiong+ji），混拼 j+s+ji 出「计算机」排首位；
    // 2. 长句中夹带混拼（womfjsji → 我们计算机）可整句出、也可分步上屏精确消费键数；
    // 3. 3 键纯简拼（jsj → 计算机）进入候选；
    // 4. 2 键合法双拼（zg = zeng / z'g）保留纯双拼单字在前，高频简拼词紧随其后进首页；
    // 5. 常见纯双拼整词（nihc 你好、dajx 大家、womf 我们）稳居首位，不被简拼劫持（#374）。
    let dictionary = Dictionary::parse(
        "计算机\tji suan ji\t900000\n\
         囧\tjiong\t2000\n\
         及\tji\t50000\n\
         窘境\tjiong jing\t500\n\
         我们\two men\t950000\n\
         我\two\t900000\n\
         们\tmen\t400000\n\
         你好\tni hao\t900000\n\
         你还吃\tni hai chi\t3000\n\
         大家\tda jia\t900000\n\
         打鸡血\tda ji xue\t3000\n\
         增\tzeng\t80000\n\
         曾\tzeng\t70000\n\
         赠\tzeng\t60000\n\
         憎\tzeng\t5000\n\
         中国\tzhong guo\t950000\n\
         整个\tzheng ge\t400000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dictionary).with_learner(Box::new(WordLearner::default()));
    engine.set_shuangpin(Some(Scheme::Xiaohe));

    // 关闭时 jsji 只能按 jiong+ji 拼，不出「计算机」
    engine.set_input("jsji");
    assert!(!texts_of(&engine).contains(&"计算机".to_owned()));

    // 开启「始终允许简拼」
    engine.set_shuangpin_abbreviation(true);

    // 1. jsji → 计算机排第一，上屏吃净 4 键
    engine.set_input("jsji");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "计算机");
    assert_eq!(query.marked_text(), "j's'ji");
    let top = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&top), "计算机");
    assert!(engine.composition().is_empty());

    // 2. womfjsji → 我们计算机，且支持分步先选「我们」再选「计算机」精确消费
    engine.set_input("womfjsji");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "我们计算机");
    let women = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "我们")
        .cloned()
        .unwrap();
    engine.commit(&women);
    assert_eq!(engine.composition().text(), "jsji");
    let rest_top = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(rest_top.text, "计算机");
    engine.commit(&rest_top);
    assert!(engine.composition().is_empty());

    // 3. jsj → 3 键纯简拼命中「计算机」
    engine.set_input("jsj");
    assert!(
        texts_of(&engine).iter().take(5).any(|t| t == "计算机"),
        "{:?}",
        texts_of(&engine)
    );

    // 4. zg → 前 3 纯双拼单字（增/曾/赠），第 4 位紧跟高频简拼词「中国」，上屏消费全部 2 键
    engine.set_input("zg");
    let zg = texts_of(&engine);
    assert_eq!(zg[0], "增", "{zg:?}");
    let zhongguo_pos = zg.iter().position(|t| t == "中国").unwrap();
    assert!(
        (1..=4).contains(&zhongguo_pos),
        "中国应在首页紧跟纯双拼单字之后：{zg:?}"
    );
    let zhongguo = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "中国")
        .unwrap();
    engine.commit(&zhongguo);
    assert!(engine.composition().is_empty());

    // 5. 纯双拼整词零劫持
    for (input, expected) in [("nihc", "你好"), ("dajx", "大家"), ("womf", "我们")] {
        engine.set_input(input);
        assert_eq!(texts_of(&engine)[0], expected, "{input}");
    }

    // 6. 其他方案（智能 ABC 的 `i` 仅作韵母、微软的 `;` 为 ing 韵母）也能正常混拼
    let mut abc = Engine::new(
        Dictionary::parse("计算机\tji suan ji\t900000\n囧\tjiong\t2000\n及\tji\t50000\n").unwrap(),
    );
    abc.set_shuangpin(Some(Scheme::Abc));
    abc.set_shuangpin_abbreviation(true);
    abc.set_input("jsji");
    assert_eq!(texts_of(&abc)[0], "计算机");

    let mut ms = Engine::new(
        Dictionary::parse("具体情况\tju ti qing kuang\t900000\n具体情\tju ti qing\t50000\n")
            .unwrap(),
    );
    ms.set_shuangpin(Some(Scheme::Microsoft));
    ms.set_shuangpin_abbreviation(true);
    ms.set_input("jtq;");
    assert_eq!(texts_of(&ms)[0], "具体情");
}

#[test]
fn shuangpin_full_selection_feeds_abbreviation_learning_and_retracts() {
    // 全码双拼选过的词按声母串反哺简拼（翘舌保留 zh/ch/sh，其余取首字母）：
    // 1. 小鹤 uiuj（shi'shan）选「屎山」记 `^shsh`，之后打 `uu` 在保留 `shu` 单字在前的前提下将「屎山」顶进首个简拼词位；
    // 2. 直接在 `uu` 下选过的「实时」权重仍高于全码反哺的「屎山」；
    // 3. 跨方案（非翘舌词如 kdfa → 库房 记 `^kf`）与全拼 `kf` 互通；
    // 4. 退格撤回后 `^shsh` 同步撤回，不再排在前列；
    // 5. 补充词库里的 3 字词全码选过后，3 键纯简拼也能找回。
    let primary = Dictionary::parse(
        "书\tshu\t500000\n\
         数\tshu\t450000\n\
         树\tshu\t400000\n\
         事实\tshi shi\t300000\n\
         实时\tshi shi\t200000\n\
         上市\tshang shi\t180000\n\
         屎山\tshi shan\t500\n\
         开发\tkai fa\t500000\n\
         客服\tke fu\t400000\n\
         库房\tku fang\t500\n\
         肯\tken\t300000\n\
         垦\tken\t100000\n",
    )
    .unwrap();
    let mut secondary = Dictionary::parse("开发者\tkai fa zhe\t200\n").unwrap();
    secondary.set_secondary(true);
    let mut engine = Engine::new(primary).with_learner(Box::new(WordLearner::default()));
    engine.set_extra_dictionaries(vec![secondary]);
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_shuangpin_abbreviation(true);

    // 未选过前，低频词「屎山」不会排进 `uu` 前 5
    engine.set_input("uu");
    assert!(
        !texts_of(&engine).iter().take(5).any(|t| t == "屎山"),
        "{:?}",
        texts_of(&engine)
    );

    // 全码小鹤 `uiuj` 选「屎山」→ 记 `^shsh`
    engine.set_input("uiuj");
    let shishan = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "屎山")
        .unwrap();
    engine.commit(&shishan);

    // 再打 `uu`：前排仍留给 `shu` 单字，但「屎山」已顶到「事实 / 实时」前面（首个简拼词位）
    engine.set_input("uu");
    let uu_after = texts_of(&engine);
    assert_eq!(uu_after[0], "书", "2 键纯双拼单字仍应排首位：{uu_after:?}");
    let shishan_pos = uu_after.iter().position(|t| t == "屎山").unwrap();
    let shishi_pos = uu_after.iter().position(|t| t == "事实").unwrap();
    assert!(
        shishan_pos < shishi_pos,
        "全码选过的「屎山」应排在未选过的「事实」前面：{uu_after:?}"
    );

    // 在 `uu` 下直接选「实时」，直接选择层级应压过全码反哺的「屎山」
    let shishi = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "实时")
        .unwrap();
    engine.commit(&shishi);
    engine.set_input("uu");
    let uu_direct = texts_of(&engine);
    assert!(
        uu_direct.iter().position(|t| t == "实时").unwrap()
            < uu_direct.iter().position(|t| t == "屎山").unwrap(),
        "直接简拼选择应压过全码反哺：{uu_direct:?}"
    );

    // 全码选非翘舌词「库房」（kufh = ku'fang → `^kf`），切回全拼打 `kf` 也能直接命中反哺
    engine.set_input("kufh");
    let kufang = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "库房")
        .unwrap();
    engine.commit(&kufang);
    engine.set_shuangpin(None);
    engine.set_input("kf");
    let full_kf = texts_of(&engine);
    assert_eq!(
        full_kf[0], "库房",
        "非翘舌双拼反哺应与全拼简拼互通：{full_kf:?}"
    );

    // 补充词库 3 字词「开发者」全码选过后，3 键纯简拼 `kfv` 也能找回并靠前
    engine.set_shuangpin(Some(Scheme::Xiaohe));
    engine.set_input("kdfave");
    let kaifazhe = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "开发者")
        .unwrap();
    engine.commit(&kaifazhe);
    engine.set_input("kfv");
    assert!(
        texts_of(&engine).iter().take(3).any(|t| t == "开发者"),
        "{:?}",
        texts_of(&engine)
    );

    // 退格撤回刚选的「开发者」后再改选，应撤回其 `^kfzh` 反哺记录
    for _ in 0..3 {
        engine.note_backspace();
    }
    engine.set_input("kdfave");
    let kaifa = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "开发")
        .unwrap();
    engine.commit(&kaifa);
    engine.clear();
    engine.set_input("kfv");
    assert!(
        !texts_of(&engine).iter().take(3).any(|t| t == "开发者"),
        "退格撤回后应清除全码反哺：{:?}",
        texts_of(&engine)
    );
}
