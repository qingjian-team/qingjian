//! 候选与敲的键对不齐时谁参加重排：没打完的末音节、整段读法与纠错整句。

use super::*;

/// 短语模型偏爱更常用的「生平」。
struct ShengpingPhraseModel;

impl crate::sentence::PhraseModel for ShengpingPhraseModel {
    fn score(&self, _context: &str, texts: &[&str]) -> Vec<f64> {
        texts
            .iter()
            .map(|text| if *text == "生平" { -1.0 } else { -8.0 })
            .collect()
    }
}

#[test]
fn choice_requires_model_support_to_leave_the_leading_alignment() {
    let dictionary = "生僻\tsheng pi\t9000\n生坯\tsheng pi\t100\n生平\tsheng ping\t500\n";
    for (input, logits, expected) in [
        ("shengpi", vec![("生平", 1.0), ("生坯", 2.0)], "生僻"),
        // 生平只比单个同音词略高，未超过首条读法的总概率。
        ("shengpi", vec![("生平", 0.2)], "生僻"),
        ("shengpi", vec![("生平", 10.0)], "生平"),
        ("shengpi", vec![("生坯", 10.0)], "生坯"),
        ("shengp", vec![("生平", 10.0)], "生平"),
    ] {
        let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
        engine.set_phrase_model(Some(Arc::new(ShengpingPhraseModel)));
        engine.set_choice_model(Some(Arc::new(PrefixPrefers(logits))));
        engine.set_input(input);
        assert_eq!(first_texts(&engine)[0], "生僻");
        settle(&mut engine);
        assert_eq!(first_texts(&engine)[0], expected, "{input}");
        assert!(engine.last_choice_scores().iter().any(|s| s.text == "生平"));
    }
}

#[test]
fn whole_reading_competes_as_a_group_but_peers_keep_their_individual_scores() {
    let mut engine = Engine::new(
        Dictionary::parse("生僻\tsheng pi\t9000\n生皮\tsheng pi\t100\n生平\tsheng ping\t500\n")
            .unwrap(),
    );
    engine.set_phrase_model(Some(Arc::new(FlatPhraseModel)));
    engine.set_choice_model(Some(Arc::new(PrefixPrefers(vec![
        ("生皮", 1.0),
        ("生平", 4.5),
    ]))));
    engine.set_input("shengpi");
    assert_eq!(first_texts(&engine)[0], "生僻");
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "生僻");
    let scores = engine.last_choice_scores();
    assert_eq!(scores[2].text, "生平");
    assert!(scores[2].model + scores[2].prior > scores[0].model + scores[0].prior);
}

#[test]
fn incomplete_word_competes_with_a_single_composed_sentence_on_the_same_scale() {
    let mut engine =
        Engine::new(Dictionary::parse("餐卡\tcan ka\t100\n参考\tcan kao\t9000\n").unwrap());
    engine.set_phrase_model(Some(Arc::new(FlatPhraseModel)));
    engine.set_choice_model(Some(Arc::new(PrefixPrefers(vec![("参考", 4.0)]))));
    engine.set_input("canka");
    // 固定两条候选的来源，单测只比较融合尺度，不依赖词图是否刚好拼出了「餐卡」。
    let mut items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "餐卡");
    items[0].kind = CandidateKind::Sentence;
    settle(&mut engine);
    assert!(engine.rerank_choices(&mut items, None).is_none());
    assert_eq!(items[0].text, "参考");
    assert_eq!(engine.last_choice_scores()[0].language_model, -12.0);
}

#[test]
fn choice_can_promote_words_with_an_incomplete_last_syllable() {
    for (input, initial, word, dictionary) in [
        (
            "niha",
            "你哈",
            "你好",
            "你哈\tni ha\t100\n你好\tni hao\t9000\n",
        ),
        (
            "kenen",
            "肯恩",
            "可能",
            "肯恩\tken en\t100\n可能\tke neng\t9000\n",
        ),
        (
            "canka",
            "餐卡",
            "参考",
            "餐卡\tcan ka\t100\n参考\tcan kao\t9000\n",
        ),
        (
            "gongka",
            "工卡",
            "公开",
            "工卡\tgong ka\t100\n公开\tgong kai\t9000\n",
        ),
        (
            "bunen",
            "不嫩",
            "不能",
            "不嫩\tbu nen\t100\n不能\tbu neng\t9000\n",
        ),
        (
            "meiyo",
            "没哟",
            "没有",
            "没哟\tmei yo\t100\n美哟\tmei yo\t10\n没有\tmei you\t9000\n",
        ),
    ] {
        let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
        engine.set_choice_model(Some(Arc::new(PrefixPrefers(vec![(word, 10.0)]))));
        engine.set_input(input);
        assert_eq!(first_texts(&engine)[0], initial, "{input}");
        settle(&mut engine);
        assert_eq!(first_texts(&engine)[0], word, "{input}");
    }
}

/// 只认几个词的语言模型：敲错边（`su` 少敲一个 i）读出的 虽然 分数压过原样的 肃然。
struct SuranModel;

impl crate::sentence::LanguageModel for SuranModel {
    fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
        match word {
            "虽然" => Some(-5.0),
            "肃然" => Some(-14.0),
            "然" => Some(-9.0),
            "苏" => Some(-9.0),
            _ => None,
        }
    }
}

#[test]
fn the_choice_model_does_not_promote_a_corrected_sentence() {
    // 原样读得通（肃然），敲错边读出的 虽然 只当第二条。知意会把它当成 `su` 是 `sui` 的简拼对齐上，
    // 再偏爱它也不许提到第一：重排里的语言模型分与位置先验只看词常不常用（上屏 → 商品、这俩 → 这里）
    let dictionary = "肃然	su ran	500
虽然	sui ran	900000
苏	su	5000
然	ran	9000
";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(SuranModel));
    engine.set_choice_model(Some(Arc::new(PrefixPrefers(vec![("虽然", 100.0)]))));
    engine.set_input("suran");
    let before: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(before[0], "肃然", "{before:?}");
    assert!(before.iter().any(|t| t == "虽然"), "{before:?}");
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "肃然");
}

#[test]
fn rerank_orders_runner_up_sentence_before_trimming() {
    let mut engine = Engine::new(
        Dictionary::parse(
            "去\tqu\t5000\n公园\tgong yuan\t5000\n三部\tsan bu\t9000\n散步\tsan bu\t500\n散布\tsan bu\t400\n",
        )
        .unwrap(),
    );
    engine.set_choice_model(Some(Arc::new(PrefixPrefers(vec![
        ("去公园散步", 8.0),
        ("去公园散布", 6.0),
        ("去公园三部", -4.0),
    ]))));
    engine.set_input("qugongyuansanbu");
    let _ = engine.query();
    settle(&mut engine);
    let texts = first_texts(&engine);
    // 5 音节前台只留 2 条整句：次优应保留模型排第 2 的「去公园散布」，而非静态词图第 1 但模型打分更低的「去公园三部」
    assert_eq!(texts[0], "去公园散步", "{texts:?}");
    assert_eq!(texts[1], "去公园散布", "{texts:?}");
}
