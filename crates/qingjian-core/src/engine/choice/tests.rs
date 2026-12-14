use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use qingjian_dictionary::Dictionary;

use super::*;

/// 假选词模型：每条都盖住整段，偏爱某个文本。
struct Prefers(&'static str);

impl ChoiceModel for Prefers {
    fn align(&self, _keys: &str, _syllables: &[String]) -> Option<Vec<u32>> {
        Some(vec![1])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        texts
            .iter()
            .map(|t| if *t == self.0 { 100.0 } else { 0.0 })
            .collect()
    }
}

fn first_texts(engine: &Engine) -> Vec<String> {
    let query = engine.query().unwrap();
    query
        .candidates
        .items
        .iter()
        .take(2)
        .map(|c| c.text.clone())
        .collect()
}

#[test]
fn choice_waits_for_the_shell_then_moves_the_pick_up() {
    let mut engine =
        Engine::new(Dictionary::parse("开发\tkai fa\t9000\n开罚\tkai fa\t10\n").unwrap());
    engine.set_choice_model(Some(Arc::new(Prefers("开罚"))));
    for c in "kaifa".chars() {
        engine.push(c);
    }
    assert_eq!(first_texts(&engine), ["开发", "开罚"]);
    assert!(engine.rescoring_pending());
    // 先出字（这个模型出不了，记下不再算），重查后再给新的一页打分
    settle(&mut engine);
    assert_eq!(first_texts(&engine), ["开罚", "开发"]);
    assert!(!engine.rescoring_pending());
    let note = engine.last_choice.get().expect("排过这页");
    assert_eq!((note.from, note.ctx, note.app), (1, 0, false));
}

/// 假选词模型：选词打分一律相同（不重排），按音节出字时偏爱给定的字。
struct Composes(&'static [char]);

impl ChoiceModel for Composes {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (syllables.concat() == keys).then(|| vec![1; syllables.len()])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        vec![0.0; texts.len()]
    }

    fn compose(&self, _context: &str, syllables: &[(&str, bool)]) -> Option<CharTable> {
        let index: HashMap<char, u32> = "在再见剑"
            .chars()
            .enumerate()
            .map(|(i, c)| (c, i as u32))
            .collect();
        let rows = (0..syllables.len())
            .map(|_| {
                "在再见剑"
                    .chars()
                    .map(|c| if self.0.contains(&c) { 0.0 } else { -10.0 })
                    .collect()
            })
            .collect();
        Some(CharTable::new(Arc::new(index), rows))
    }
}

fn settle(engine: &mut Engine) {
    let started = Instant::now();
    while engine.rescoring_pending() {
        assert!(engine.request_rescoring());
        while !engine.poll_rescoring() {
            assert!(started.elapsed() < Duration::from_secs(5), "后台没回结果");
            std::thread::sleep(Duration::from_millis(5));
        }
        engine.query().unwrap();
    }
}

#[test]
fn sentence_uses_the_char_table_once_it_arrives() {
    let mut engine = Engine::new(
        Dictionary::parse("在\tzai\t9000\n再\tzai\t100\n见\tjian\t9000\n剑\tjian\t50\n").unwrap(),
    );
    engine.set_choice_model(Some(Arc::new(Composes(&['再']))));
    for c in "zaijian".chars() {
        engine.push(c);
    }
    // 按键时字分布还没算：照词频；算好后 再 压过词频高的 在
    assert_eq!(first_texts(&engine)[0], "在见");
    settle(&mut engine);
    assert_eq!(first_texts(&engine)[0], "再见");
}

#[test]
fn typing_key_by_key_only_keeps_the_latest_compose_requests() {
    let mut engine = Engine::new(
        Dictionary::parse(
            "在	zai	9000
再	zai	100
见	jian	9000
剑	jian	50
",
        )
        .unwrap(),
    );
    engine.set_choice_model(Some(Arc::new(Composes(&['再']))));
    for c in "zaijianzaijian".chars() {
        engine.push(c);
        engine.query().unwrap();
    }
    let choice = engine.choice.as_ref().unwrap();
    let wanted = choice.compose_wanted.borrow();
    assert!(!wanted.is_empty());
    assert!(
        wanted.iter().all(|request| request.syllables.len() == 4),
        "只该剩整段输入的请求：{:?}",
        wanted.iter().map(|r| &r.syllables).collect::<Vec<_>>()
    );
}

#[test]
fn altered_readings_get_a_fixed_cost_not_the_table() {
    let index: HashMap<char, u32> = [('再', 0), ('在', 1)].into_iter().collect();
    let table = CharTable::new(Arc::new(index), vec![vec![0.0, -6.0]]);
    let typed = [qingjian_dictionary::SyllablePattern::complete("zai")];
    let reading = |s: &str| vec![s.to_owned()];
    assert_eq!(char_emission(&table, &typed, 0, "再", &reading("zai")), 0.0);
    assert_eq!(
        char_emission(&table, &typed, 0, "在", &reading("zai")),
        -6.0 * table.weight()
    );
    // 敲错边读成 cai 的字：字分布是按 zai 出的，说明不了它
    assert_eq!(
        char_emission(&table, &typed, 0, "才", &reading("cai")),
        table.altered() * table.weight()
    );
}

/// 模型给了自己的档案，字分布得分与上文上限都按各自档案算，互不干扰。
#[test]
fn a_model_can_weigh_its_own_char_table() {
    let index: HashMap<char, u32> = [('再', 0), ('在', 1)].into_iter().collect();
    let table = CharTable::new(Arc::new(index), vec![vec![0.0, -6.0]]).with_weight(0.25);
    let typed = [qingjian_dictionary::SyllablePattern::complete("zai")];
    assert_eq!(
        char_emission(&table, &typed, 0, "在", &["zai".to_owned()]),
        -1.5
    );
    let custom = ChoiceProfile {
        emission_weight: 0.4,
        emission_floor: -8.0,
        altered_emission: -2.0,
        max_context_chars: 256,
        ..ChoiceProfile::default()
    };
    let table = table.with_profile(custom);
    assert_eq!(
        char_emission(&table, &typed, 0, "才", &["cai".to_owned()]),
        -0.8
    );
    assert_eq!(ChoiceTier::Accurate.context_chars_capped(false, 256), 256);
    assert_eq!(ChoiceTier::Balanced.context_chars_capped(false, 256), 64);
    assert_eq!(ChoiceTier::Balanced.context_chars_capped(false, 32), 32);
}

#[test]
fn the_model_picks_from_more_sentences_than_the_list_shows() {
    let mut engine =
        Engine::new(Dictionary::parse("是\tshi\t1000\n时\tshi\t100\n事\tshi\t10\n").unwrap());
    // 两处不是最常用字：词图里排在第九，显示的只有前三条
    engine.set_choice_model(Some(Arc::new(Prefers("是是时时"))));
    // 准确档看前 18 条：16 条整句都在模型的窗口里
    engine.set_choice_tier(ChoiceTier::Accurate);
    for c in "shishishishi".chars() {
        engine.push(c);
    }
    let sentences = |engine: &Engine| {
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .filter(|c| c.kind == CandidateKind::Sentence)
            .map(|c| c.text.clone())
            .collect::<Vec<_>>()
    };
    let before = sentences(&engine);
    assert_eq!(before.len(), crate::engine::SENTENCE_CANDIDATES);
    assert!(!before.contains(&"是是时时".to_owned()), "{before:?}");
    settle(&mut engine);
    let after = sentences(&engine);
    assert_eq!(after.len(), crate::engine::SENTENCE_CANDIDATES);
    assert_eq!(after[0], "是是时时", "{after:?}");
    assert_eq!(first_texts(&engine)[0], "是是时时");
}

#[test]
fn the_shell_is_woken_once_the_result_is_ready() {
    let mut engine =
        Engine::new(Dictionary::parse("开发\tkai fa\t9000\n开罚\tkai fa\t10\n").unwrap());
    // 模型后接上、回调先给，或者反过来，都要叫得到
    let (sender, woken) = std::sync::mpsc::channel();
    engine.set_rescoring_wake(Some(Arc::new(move || {
        let _ = sender.send(());
    })));
    engine.set_choice_model(Some(Arc::new(Prefers("开罚"))));
    for c in "kaifa".chars() {
        engine.push(c);
    }
    engine.query().unwrap();
    assert!(engine.request_rescoring());
    woken
        .recv_timeout(Duration::from_secs(5))
        .expect("结果到了要叫醒壳");
    assert!(engine.poll_rescoring(), "叫醒时结果已经在通道里");
}

/// 假选词模型：像知意一样对齐，音节可以只敲了开头（`su` 对 `sui`，简拼就是这么对上的），偏爱某个文本。
struct PrefixPrefers(&'static str);

impl ChoiceModel for PrefixPrefers {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        let mut rest = keys;
        for syllable in syllables {
            let common = rest
                .bytes()
                .zip(syllable.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            if common == 0 {
                return None;
            }
            rest = &rest[common..];
        }
        rest.is_empty().then(|| vec![1; syllables.len()])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        texts
            .iter()
            .map(|t| if *t == self.0 { 100.0 } else { 0.0 })
            .collect()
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
    engine.set_choice_model(Some(Arc::new(PrefixPrefers("虽然"))));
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

/// 只记选择次数与降权的学习器。
#[derive(Default)]
struct Choices {
    choices: HashMap<String, u32>,
    demotions: HashMap<String, u32>,
}

impl crate::Learner for Choices {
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

    fn demote(&mut self, input: &str, text: &str) {
        *self
            .demotions
            .entry(format!("{input}\t{text}"))
            .or_default() += 1;
    }

    fn demotion(&self, input: &str, text: &str) -> u32 {
        self.demotions
            .get(&format!("{input}\t{text}"))
            .copied()
            .unwrap_or(0)
    }
}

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

#[test]
fn round2_snapshot_matches_fresh_query_and_invalidates_on_mutations() {
    let dictionary = "开发\tkai fa\t9000\n开罚\tkai fa\t10\n开法\tkai fa\t5\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap());
    engine.set_choice_model(Some(Arc::new(Prefers("开罚"))));
    engine.set_input("kaifa");

    // Round 0: compose pending (returns None)
    let _ = engine.query().unwrap();
    assert!(engine.request_rescoring());
    while !engine.poll_rescoring() {
        std::thread::sleep(Duration::from_millis(2));
    }
    // Round 1: compose done, score queued, pre-rerank snapshot saved
    let _ = engine.query().unwrap();
    assert!(engine.request_rescoring());
    while !engine.poll_rescoring() {
        std::thread::sleep(Duration::from_millis(2));
    }
    // Round 2: hits snapshot fast path and produces exact same result as a fresh query
    let fast = engine.query().unwrap();
    let fast_scores = engine.last_choice_scores();
    let fast_texts: Vec<String> = fast
        .candidates
        .items
        .iter()
        .map(|c| c.text.clone())
        .collect();
    // Snapshot was consumed once; next query runs full path with cached scores
    let fresh = engine.query().unwrap();
    let fresh_scores = engine.last_choice_scores();
    let fresh_texts: Vec<String> = fresh
        .candidates
        .items
        .iter()
        .map(|c| c.text.clone())
        .collect();
    assert_eq!(fast_texts, fresh_texts);
    assert_eq!(fast_scores, fresh_scores);
    assert_eq!(fast_texts[0], "开罚");

    // Verify blocking a word invalidates any saved snapshot cleanly
    engine.set_blocked_words(vec!["开罚".to_owned()]);
    let after_block = engine.query().unwrap();
    assert!(
        after_block
            .candidates
            .items
            .iter()
            .all(|c| c.text != "开罚")
    );
}

/// 严格对齐的假选词模型：只接受全拼与音节完全一致的输入（模拟真实知意 `InputVocab::align`）。
struct StrictPrefers(&'static str);

impl ChoiceModel for StrictPrefers {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        (syllables.concat() == keys).then(|| vec![1; syllables.len()])
    }

    fn letter_units(&self, _keys: &str) -> Vec<u32> {
        vec![1]
    }

    fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
        texts
            .iter()
            .map(|t| if *t == self.0 { 100.0 } else { 0.0 })
            .collect()
    }
}

#[test]
fn shuangpin_aligns_decoded_pinyin_for_choice_reranking_and_chosen_long_word() {
    // 小鹤双拼 `kdfa` 解码为 `kaifa`：知意重排应对齐解码后的全拼而非双拼原键 `kdfa`
    let mut engine =
        Engine::new(Dictionary::parse("开发\tkai fa\t9000\n开罚\tkai fa\t10\n").unwrap())
            .with_learner(Box::<Choices>::default());
    engine.set_shuangpin(Some(crate::shuangpin::Scheme::Xiaohe));
    engine.set_choice_model(Some(Arc::new(StrictPrefers("开罚"))));

    engine.set_input("kdfa");
    assert_eq!(first_texts(&engine), ["开发", "开罚"]);
    settle(&mut engine);
    assert_eq!(first_texts(&engine), ["开罚", "开发"]);

    // 3+ 字长词被用户选过后，双拼下同样按解码全拼键保护，不被选词模型翻回
    let mut long_engine = Engine::new(
        Dictionary::parse("为\twei\t90000\n未\twei\t20000\n侵权\tqin quan\t50000\n吗\tma\t90000\n")
            .unwrap(),
    )
    .with_learner(Box::<Choices>::default());
    long_engine.set_shuangpin(Some(crate::shuangpin::Scheme::Xiaohe));
    long_engine.set_choice_model(Some(Arc::new(StrictPrefers("为侵权吗"))));

    // 小鹤：wei=ww, qin=qb, quan=qr, ma=ma
    long_engine.set_input("wwqbqrma");
    let _ = long_engine.query().unwrap();
    settle(&mut long_engine);
    assert_eq!(first_texts(&long_engine)[0], "为侵权吗");

    let alt = long_engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "未侵权吗" && c.kind == CandidateKind::Sentence)
        .unwrap();
    long_engine.commit(&alt);

    long_engine.set_input("wwqbqrma");
    let _ = long_engine.query().unwrap();
    settle(&mut long_engine);
    assert_eq!(first_texts(&long_engine)[0], "未侵权吗");
}
