//! 用户选过、降过的词与选词模型的先后。

use super::*;

fn duohaijiating() -> Engine {
    // 词图拆成 多还 + 家庭 分更高，选词模型也偏爱那条整句
    let dictionary = "多孩家庭\tduo hai jia ting\t5\n多还\tduo hai\t9000\n家庭\tjia ting\t90000\n";
    let mut engine =
        Engine::new(Dictionary::parse(dictionary).unwrap()).with_learner(Box::<Choices>::default());
    engine.set_choice_model(Some(Arc::new(Prefers("多还家庭"))));
    engine.set_input("duohaijiating");
    settle(&mut engine);
    engine
}

#[test]
fn a_long_word_picked_under_these_keys_stays_ahead_of_the_sentences() {
    let mut engine = duohaijiating();
    assert_eq!(first_texts(&engine), ["多还家庭", "多孩家庭"]);
    let word = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "多孩家庭")
        .unwrap();
    engine.commit(&word);
    engine.set_input("duohaijiating");
    settle(&mut engine);
    // 选过一次就排第一，模型偏爱的整句跟在后面
    assert_eq!(first_texts(&engine), ["多孩家庭", "多还家庭"]);
}

/// 记选择次数并支持用户自造词的学习器。
#[derive(Default)]
struct UserWordChoices {
    choices: HashMap<String, u32>,
    words: Vec<(String, Vec<String>)>,
    dictionary: Option<Dictionary>,
}

impl crate::Learner for UserWordChoices {
    fn record(&mut self, _candidate: &Candidate) {}

    fn weight(&self, _text: &str) -> u32 {
        0
    }

    fn record_choice(&mut self, input: &str, _reading: &str, text: &str) {
        *self.choices.entry(format!("{input}\t{text}")).or_default() += 1;
    }

    fn choice_weight(&self, input: &str, text: &str) -> u32 {
        self.choices
            .get(&format!("{input}\t{text}"))
            .copied()
            .unwrap_or(0)
    }

    fn learn_word(&mut self, text: &str, syllables: &[String]) {
        self.words.push((text.to_owned(), syllables.to_vec()));
        let tsv: String = self
            .words
            .iter()
            .map(|(w, s)| format!("{w}\t{}\t100\n", s.join(" ")))
            .collect();
        self.dictionary = Dictionary::parse(&tsv).ok();
    }

    fn user_words(&self) -> Option<&Dictionary> {
        self.dictionary.as_ref()
    }
}

#[test]
fn a_short_user_word_picked_under_these_keys_stays_ahead_of_the_choice_model() {
    // 2 字用户自造词（清简）不在模型词表里：选词模型偏爱 氢键，但用户在该键串下选过后不该再被模型顶下去
    let dictionary = "氢键\tqing jian\t90000\n清\tqing\t5000\n简\tjian\t5000\n";
    let mut learner = UserWordChoices::default();
    learner.learn_word("清简", &["qing".into(), "jian".into()]);
    let mut engine =
        Engine::new(Dictionary::parse(dictionary).unwrap()).with_learner(Box::new(learner));
    engine.set_choice_model(Some(Arc::new(Prefers("氢键"))));

    engine.set_input("qingjian");
    let _ = engine.query().unwrap();
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "氢键");

    let user_word = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "清简")
        .unwrap();
    engine.commit(&user_word);

    engine.set_input("qingjian");
    let _ = engine.query().unwrap();
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "清简");
}

#[test]
fn a_three_char_dictionary_word_picked_under_these_keys_stays_ahead_of_the_choice_model() {
    // 3 字词库词（左上角）在语言模型缺失、选词模型偏爱拆拼整句（做上叫）时，选过一次就该排在最前
    let dictionary = "左上角\tzuo shang jiao\t5\n做上\tzuo shang\t9000\n叫\tjiao\t90000\n";
    let mut engine =
        Engine::new(Dictionary::parse(dictionary).unwrap()).with_learner(Box::<Choices>::default());
    engine.set_choice_model(Some(Arc::new(Prefers("做上叫"))));

    engine.set_input("zuoshangjiao");
    settle(&mut engine);
    assert_eq!(first_texts(&engine), ["做上叫", "左上角"]);

    let word = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "左上角")
        .unwrap();
    engine.commit(&word);

    engine.set_input("zuoshangjiao");
    settle(&mut engine);
    assert_eq!(first_texts(&engine), ["左上角", "做上叫"]);
}

#[test]
fn demoted_candidate_is_not_repromoted_by_the_choice_model() {
    let mut engine =
        Engine::new(Dictionary::parse("开发\tkai fa\t9000\n开罚\tkai fa\t10\n").unwrap())
            .with_learner(Box::<Choices>::default());
    engine.set_choice_model(Some(Arc::new(Prefers("开罚"))));
    engine.set_input("kaifa");
    let _ = engine.query().unwrap();
    settle(&mut engine);
    assert_eq!(first_texts(&engine), ["开罚", "开发"]);

    let top = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(top.text, "开罚");
    engine.demote(&top);

    // 即使选词模型依然偏爱 开罚，手动降权后也不应把它再拉回第 1 位
    let _ = engine.query().unwrap();
    settle(&mut engine);
    assert_eq!(first_texts(&engine), ["开发", "开罚"]);
}

#[test]
fn chosen_three_char_sentence_stays_ahead_of_choice_model() {
    // 选过的 4 字备选整句（未侵权吗）应与 3+ 字词库词享受同等选择记忆保护，不被选词模型翻回 为侵权吗
    let dictionary = "为\twei\t90000\n未\twei\t20000\n侵权\tqin quan\t50000\n吗\tma\t90000\n";
    let mut engine =
        Engine::new(Dictionary::parse(dictionary).unwrap()).with_learner(Box::<Choices>::default());
    engine.set_choice_model(Some(Arc::new(Prefers("为侵权吗"))));

    engine.set_input("weiqinquanma");
    let _ = engine.query().unwrap();
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "为侵权吗");

    let alt = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "未侵权吗" && c.kind == CandidateKind::Sentence)
        .unwrap();
    engine.commit(&alt);

    engine.set_input("weiqinquanma");
    let _ = engine.query().unwrap();
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "未侵权吗");
}

/// 温和偏爱模型：比首位多 2.0 logit，足以跨过未学词放宽后的 0.25 位置先验（~0.84 nat），
/// 但跨不过已学词的完整位置先验（~3.37 nat）。
struct MildlyPrefers(&'static str, f32);

impl ChoiceModel for MildlyPrefers {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (syllables.concat() == keys).then(|| vec![1; syllables.len()])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        texts
            .iter()
            .map(|t| if *t == self.0 { self.1 } else { 0.0 })
            .collect()
    }
}

#[test]
fn unlearned_word_with_context_relaxes_rank_prior_but_learned_word_keeps_it() {
    let mut engine =
        Engine::new(Dictionary::parse("尝试\tchang shi\t9000\n常识\tchang shi\t1000\n").unwrap())
            .with_learner(Box::<Choices>::default());
    engine.set_choice_model(Some(Arc::new(MildlyPrefers("常识", 2.0))));

    // 无前文时保持完整位置先验（-3.37 nat）：2.0 logit 差不足以推翻词频首位
    engine.set_input("changshi");
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "尝试");

    // 给了 ≥2 汉字的真实前文且首位未学过：位置先验缩到 0.25，模型按语境把「常识」推到首位
    engine.set_rescoring_context(Some("最基本的生活".to_owned()));
    engine.set_input("changshi");
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "常识");
    let scores = engine.last_choice_scores();
    assert!(
        (scores[1].prior - UNLEARNED_CONTEXT_PRIOR_SCALE * CHINESE_RANK_LOG_PROB[1]).abs() < 1e-6,
        "{scores:?}"
    );

    // 用户实际选过首位「尝试」后，已学词恢复完整位置先验保护个人选择习惯
    let first_word = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "尝试")
        .unwrap();
    engine.commit(&first_word);

    engine.set_rescoring_context(Some("最基本的生活".to_owned()));
    engine.set_input("changshi");
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "尝试");
    let scores = engine.last_choice_scores();
    assert!(
        (scores[1].prior - CHINESE_RANK_LOG_PROB[1]).abs() < 1e-6,
        "{scores:?}"
    );
}

#[test]
fn unlearned_context_relaxation_only_touches_the_typed_reading() {
    // 放宽只缩敲出读音（`sheng pi`）那一组；其他读法与补全（`生平`）保持满额语言模型分与完整先验，护住敲的读音
    let mut engine = Engine::new(
        Dictionary::parse("生僻\tsheng pi\t9000\n生皮\tsheng pi\t100\n生平\tsheng ping\t500\n")
            .unwrap(),
    );
    engine.set_phrase_model(Some(Arc::new(FlatPhraseModel)));
    engine.set_choice_model(Some(Arc::new(PrefixPrefers(vec![("生平", 1.0)]))));
    engine.set_rescoring_context(Some("这个字比较".to_owned()));
    engine.set_input("shengpi");
    assert_eq!(first_texts(&engine)[0], "生僻");
    settle(&mut engine);
    let scores = engine.last_choice_scores();
    let score = |text: &str| scores.iter().find(|s| s.text == text).unwrap();
    let (aligned, other) = (score("生皮"), score("生平"));
    assert!(
        (aligned.language_model - UNLEARNED_CONTEXT_LM_SCALE * other.language_model).abs() < 1e-9,
        "{scores:?}"
    );
    assert!(
        (aligned.prior
            - UNLEARNED_CONTEXT_PRIOR_SCALE * CHINESE_RANK_LOG_PROB[aligned.rank.min(WINDOW - 1)])
        .abs()
            < 1e-9,
        "{scores:?}"
    );
    assert!(
        (other.prior - CHINESE_RANK_LOG_PROB[other.rank.min(WINDOW - 1)]).abs() < 1e-9,
        "{scores:?}"
    );
}
