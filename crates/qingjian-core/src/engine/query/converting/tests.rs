use std::sync::Arc;
use std::time::Duration;

use qingjian_dictionary::Dictionary;

use crate::engine::Learner;
use crate::engine::choice::{ChoiceModel, ChoiceTier};
use crate::{CandidateKind, Engine};

struct Prefers(&'static str);

impl ChoiceModel for Prefers {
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

struct StaticUserWords(Dictionary);

impl Learner for StaticUserWords {
    fn record(&mut self, _candidate: &crate::Candidate) {}
    fn weight(&self, _text: &str) -> u32 {
        0
    }
    fn user_words(&self) -> Option<&Dictionary> {
        Some(&self.0)
    }
}

fn settle(engine: &mut Engine) {
    let started = std::time::Instant::now();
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
fn three_syllable_sentences_offer_alternates_and_rerank_with_choice_model() {
    let dict = Dictionary::parse(
        "陈\tchen\t50000\n趁\tchen\t15000\n沉\tchen\t12000\n后台\thou tai\t60000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dict);
    engine.set_input("chenhoutai");
    let sentences: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text)
        .collect();
    assert!(sentences.len() >= 2, "{sentences:?}");
    assert_eq!(sentences[0], "陈后台");
    assert!(sentences.contains(&"趁后台".to_owned()), "{sentences:?}");

    engine.set_choice_model(Some(Arc::new(Prefers("趁后台"))));
    let _ = engine.query().unwrap();
    settle(&mut engine);
    let top = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(top.text, "趁后台");
}

#[test]
fn sentence_display_limit_declines_with_length_while_keeping_choice_pool() {
    let dict = Dictionary::parse("是\tshi\t1000\n时\tshi\t800\n事\tshi\t600\n").unwrap();
    let mut engine = Engine::new(dict);

    // 5 音节前台最多 2 条整句
    engine.set_input("shishishishishi");
    let five: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text)
        .collect();
    assert_eq!(five.len(), 2, "{five:?}");

    // 7 音节前台最多 2 条整句，但后台接知意时仍可从多路径里把第 2 位之外的整句重排到第 1 位
    engine.set_choice_model(Some(Arc::new(Prefers("是是时是是是是"))));
    engine.set_choice_tier(ChoiceTier::Accurate);
    engine.set_input("shishishishishishishi");
    let before = engine.query().unwrap().candidates.items;
    let before_sentences: Vec<&str> = before
        .iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(before_sentences.len(), 2, "{before_sentences:?}");
    assert!(
        !before_sentences.contains(&"是是时是是是是"),
        "重排前目标整句应在第 2 位之外: {before_sentences:?}"
    );
    assert_eq!(
        before[2].kind,
        CandidateKind::Chinese,
        "第 3 位应立刻露出拆句词"
    );

    settle(&mut engine);
    let after = engine.query().unwrap().candidates.items;
    let after_sentences: Vec<&str> = after
        .iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(after_sentences.len(), 2, "{after_sentences:?}");
    assert_eq!(after[0].text, "是是时是是是是");
}

#[test]
fn static_alternate_drops_much_weaker_sentence() {
    // 第 2 条路径落后超过 STATIC_ALTERNATE_SCORE_MARGIN (4.5 nat) 时不应挤占词级候选
    let dict = Dictionary::parse("陈\tchen\t100000\n侲\tchen\t1\n后台\thou tai\t60000\n").unwrap();
    let mut engine = Engine::new(dict);
    engine.set_input("chenhoutai");
    let sentences: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text)
        .collect();
    assert_eq!(sentences, ["陈后台"]);
}

#[test]
fn user_word_single_node_does_not_kill_real_sentence_alternates() {
    let dict = Dictionary::parse(
        "刚\tgang\t50000\n忘\twang\t40000\n说了\tshuo le\t60000\n钢网\tgang wang\t2000\n",
    )
    .unwrap();
    let user_words = Dictionary::parse("钢网说了\tgang wang shuo le\t100000\n").unwrap();
    let mut engine = Engine::new(dict).with_learner(Box::new(StaticUserWords(user_words)));
    engine.set_input("gangwangshuole");
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(4)
        .map(|c| c.text)
        .collect();
    assert_eq!(texts[0], "钢网说了", "{texts:?}");
    assert_eq!(texts[1], "刚忘说了", "误学自造词不得蒸发真整句：{texts:?}");

    // 接入知意后，真整句与用户词同台竞争，可被上下文翻到首位
    engine.set_choice_model(Some(Arc::new(Prefers("刚忘说了"))));
    let _ = engine.query().unwrap();
    settle(&mut engine);
    let top = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(top.text, "刚忘说了");
}

#[test]
fn choice_window_keeps_trailing_whole_word_behind_sentence_pool() {
    // Balanced 档 window = 9：16 条整句排在前面时，紧随其后的全覆盖词库词不得被挤出重排窗口
    let dict = Dictionary::parse(
        "不\tbu\t90000\n补\tbu\t80000\n部\tbu\t70000\n许\txu\t90000\n须\txu\t80000\n呀\tya\t90000\n压\tya\t80000\n亚\tya\t70000\n不需要\tbu xu yao\t95000\n",
    )
    .unwrap();
    struct PrefersPrefixWord;
    impl ChoiceModel for PrefersPrefixWord {
        fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
            if syllables.concat() == keys || (keys == "buxuya" && syllables == ["bu", "xu", "yao"])
            {
                Some(vec![1; syllables.len()])
            } else {
                None
            }
        }
        fn letter_units(&self, _keys: &str) -> Vec<u32> {
            vec![1]
        }
        fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
            texts
                .iter()
                .map(|t| if *t == "不需要" { 100.0 } else { 0.0 })
                .collect()
        }
    }
    let mut engine = Engine::new(dict);
    engine.set_choice_model(Some(Arc::new(PrefersPrefixWord)));
    engine.set_choice_tier(ChoiceTier::Balanced);
    engine.set_input("buxuya");
    let _ = engine.query().unwrap();
    settle(&mut engine);
    let top = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .next()
        .unwrap();
    assert_eq!(
        top.text, "不需要",
        "Balanced 档不应因整句重排池挤掉词库全覆盖补全词"
    );
}

#[test]
fn unpaired_learned_single_chars_do_not_outrank_primary_dict_word() {
    // 个人 n-gram 只有未配对的单字频次（`X → 盘` 与 `<s> → 有`，无 `有 → 盘`）时，
    // 单字拼出的整句「有盘」不得压过静态明显占优的主词库整词「U盘」。
    struct MixedLearner {
        ngram: crate::sentence::UserNgram,
    }
    impl Learner for MixedLearner {
        fn record(&mut self, _candidate: &crate::Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn user_ngram(&self) -> Option<&crate::sentence::UserNgram> {
            Some(&self.ngram)
        }
    }
    let dict = Dictionary::parse("U盘\tyou pan\t50000\n有\tyou\t80000\n盘\tpan\t5000\n").unwrap();
    let mut ngram = crate::sentence::UserNgram::default();
    ngram.record_times(
        crate::sentence::Context {
            previous: None,
            earlier: None,
        },
        "有",
        50,
    );
    for _ in 0..30 {
        ngram.record_times(
            crate::sentence::Context {
                previous: Some("看"),
                earlier: None,
            },
            "盘",
            2,
        );
    }
    let mut engine = Engine::new(dict).with_learner(Box::new(MixedLearner { ngram }));
    engine.set_input("youpan");
    let top = engine.query().unwrap().candidates.items[0].text.clone();
    assert_eq!(
        top, "U盘",
        "未配对的个人单字 n-gram 不得把主词库整词 U盘 挤下首位"
    );

    // 一旦用户确实连续打过「有 → 盘」，则允许「有盘」胜出
    let mut paired_ngram = crate::sentence::UserNgram::default();
    paired_ngram.record_times(
        crate::sentence::Context {
            previous: None,
            earlier: None,
        },
        "有",
        50,
    );
    paired_ngram.record_times(
        crate::sentence::Context {
            previous: Some("有"),
            earlier: None,
        },
        "盘",
        50,
    );
    let dict2 = Dictionary::parse("U盘\tyou pan\t50000\n有\tyou\t80000\n盘\tpan\t5000\n").unwrap();
    let mut engine2 = Engine::new(dict2).with_learner(Box::new(MixedLearner {
        ngram: paired_ngram,
    }));
    engine2.set_input("youpan");
    let top2 = engine2.query().unwrap().candidates.items[0].text.clone();
    assert_eq!(top2, "有盘");
}

#[test]
fn skipping_mislearned_user_word_demotes_it_and_promotes_real_sentence() {
    use std::collections::HashMap;
    struct SkipLearner {
        words: Dictionary,
        counts: HashMap<String, u32>,
        choices: HashMap<(String, String), u32>,
    }
    impl Learner for SkipLearner {
        fn record(&mut self, candidate: &crate::Candidate) {
            *self.counts.entry(candidate.text.clone()).or_default() += 1;
        }
        fn weight(&self, text: &str) -> u32 {
            self.counts.get(text).copied().unwrap_or(0)
        }
        fn record_choice(&mut self, input: &str, _reading: &str, text: &str) {
            *self
                .choices
                .entry((input.to_owned(), text.to_owned()))
                .or_default() += 1;
        }
        fn choice_weight(&self, input: &str, text: &str) -> u32 {
            self.choices
                .get(&(input.to_owned(), text.to_owned()))
                .copied()
                .unwrap_or(0)
        }
        fn user_words(&self) -> Option<&Dictionary> {
            Some(&self.words)
        }
        fn has_user_word(&self, text: &str) -> bool {
            text == "钢网说了"
        }
        fn penalize_skipped(&mut self, input: &str, text: &str) -> crate::engine::SkippedDelta {
            let mut choice_delta = 0;
            let mut count_delta = 0;
            if let Some(c) = self.choices.get_mut(&(input.to_owned(), text.to_owned())) {
                let prev = *c;
                *c /= 2;
                choice_delta = prev - *c;
            }
            if let Some(w) = self.counts.get_mut(text) {
                let prev = *w;
                *w /= 2;
                count_delta = prev - *w;
            }
            crate::engine::SkippedDelta {
                choice_delta,
                count_delta,
                prev_last_used: 0,
            }
        }
        fn restore_skipped(&mut self, input: &str, text: &str, delta: crate::engine::SkippedDelta) {
            if delta.choice_delta > 0 {
                *self
                    .choices
                    .entry((input.to_owned(), text.to_owned()))
                    .or_default() += delta.choice_delta;
            }
            if delta.count_delta > 0 {
                *self.counts.entry(text.to_owned()).or_default() += delta.count_delta;
            }
        }
    }
    let dict = Dictionary::parse(
        "刚\tgang\t50000\n忘\twang\t40000\n说了\tshuo le\t60000\n钢网\tgang wang\t2000\n",
    )
    .unwrap();
    let mut counts = HashMap::new();
    counts.insert("钢网说了".to_owned(), 4);
    let mut choices = HashMap::new();
    choices.insert(("gangwangshuole".to_owned(), "钢网说了".to_owned()), 3);
    let learner = SkipLearner {
        words: Dictionary::parse("钢网说了\tgang wang shuo le\t100\n").unwrap(),
        counts,
        choices,
    };
    let mut engine = Engine::new(dict).with_learner(Box::new(learner));

    // 连续两次跳过首位误学自造词「钢网说了」，改选第 2 位真整句「刚忘说了」
    for _ in 0..2 {
        engine.set_input("gangwangshuole");
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(items[0].text, "钢网说了");
        let real = items.into_iter().find(|c| c.text == "刚忘说了").unwrap();
        engine.commit(&real);
    }
    // 第 3 次输入「刚忘说了」已自动夺回首位
    engine.set_input("gangwangshuole");
    let top = engine.query().unwrap().candidates.items[0].text.clone();
    assert_eq!(top, "刚忘说了", "跳过 2 次后误学自造词应自动退位");
}

#[test]
fn personal_ngram_boost_on_lead_does_not_prune_valid_static_alternate() {
    struct BoostedNgramLearner {
        ngram: crate::sentence::UserNgram,
    }
    impl Learner for BoostedNgramLearner {
        fn record(&mut self, _candidate: &crate::Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn user_ngram(&self) -> Option<&crate::sentence::UserNgram> {
            Some(&self.ngram)
        }
    }

    // 「陈」和「趁」静态词频接近，「后台」共用词尾；给「陈 → 后台」加上强个人 n-gram 后，
    // 「陈后台」总分远高于「趁后台」（> 4.5 nat），但静态分差仍很小，不得把「趁后台」裁掉。
    let dict =
        Dictionary::parse("陈\tchen\t50000\n趁\tchen\t20000\n后台\thou tai\t60000\n").unwrap();
    let mut ngram = crate::sentence::UserNgram::default();
    ngram.record_times(
        crate::sentence::Context {
            previous: None,
            earlier: None,
        },
        "陈",
        50,
    );
    ngram.record_times(
        crate::sentence::Context {
            previous: Some("陈"),
            earlier: None,
        },
        "后台",
        50,
    );
    let mut engine = Engine::new(dict).with_learner(Box::new(BoostedNgramLearner { ngram }));
    engine.set_input("chenhoutai");
    let sentences: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .filter(|c| c.kind == CandidateKind::Sentence)
        .map(|c| c.text)
        .collect();
    assert_eq!(sentences.first().map(String::as_str), Some("陈后台"));
    assert!(
        sentences.iter().any(|text| text == "趁后台"),
        "首条整句的个人 n-gram 加成不得把静态合理的备选整句裁掉: {sentences:?}"
    );
}

#[test]
fn choice_model_scores_demoted_single_char_sentence_fairly_against_primary_word() {
    struct UnpairedNgramLearner {
        ngram: crate::sentence::UserNgram,
    }
    impl Learner for UnpairedNgramLearner {
        fn record(&mut self, _candidate: &crate::Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn user_ngram(&self) -> Option<&crate::sentence::UserNgram> {
            Some(&self.ngram)
        }
    }

    struct NeutralChoice;
    impl ChoiceModel for NeutralChoice {
        fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
            (syllables.concat() == keys).then(|| vec![1; syllables.len()])
        }
        fn letter_units(&self, _keys: &str) -> Vec<u32> {
            vec![1]
        }
        fn score(&self, _context: &str, _typed: &[u32], texts: &[&str]) -> Vec<f32> {
            vec![0.0; texts.len()]
        }
    }

    struct StaticModel;
    impl crate::sentence::LanguageModel for StaticModel {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "U盘") => Some(-7.0),
                (None, "有") => Some(-4.5),
                (Some("有"), "盘") | (None, "盘") => Some(-6.5),
                _ => None,
            }
        }
        fn is_empty(&self) -> bool {
            false
        }
    }

    let dict = Dictionary::parse("U盘\tyou pan\t50000\n有\tyou\t80000\n盘\tpan\t5000\n").unwrap();
    let mut ngram = crate::sentence::UserNgram::default();
    ngram.record_times(
        crate::sentence::Context {
            previous: None,
            earlier: None,
        },
        "有",
        100,
    );
    ngram.record_times(
        crate::sentence::Context {
            previous: Some("一"),
            earlier: None,
        },
        "盘",
        100,
    );
    // 防劫持护栏把主词库词「U盘」放回首位、单字整句「有盘」退至次位后，
    // 选词重排中次位整句不再享半价负 LM 折扣，模型概率持平时「U盘」稳居首位。
    let mut engine = Engine::new(dict)
        .with_language_model(Box::new(StaticModel))
        .with_learner(Box::new(UnpairedNgramLearner { ngram }));
    engine.set_choice_model(Some(Arc::new(NeutralChoice)));
    engine.set_input("youpan");
    let _ = engine.query().unwrap();
    settle(&mut engine);
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert_eq!(
        texts[0], "U盘",
        "选词模型概率持平时，退至次位的单字整句不得靠半价 LM 折扣反超首位主词库词: {texts:?}"
    );
    assert_eq!(
        texts[1], "有盘",
        "被拦下的单字整句仍应留在次位供备选: {texts:?}"
    );
}

#[test]
fn trailing_single_initial_user_word_does_not_vaporize_sentence() {
    // 末尾只敲到落单声母（`gangwangshuol`）且仅命中用户自造词时不得早退，
    // 仍应继续生成真整句「刚忘说了」放在前排，避免用户词蒸发真整句。
    let dict = Dictionary::parse(
        "刚\tgang\t50000\n忘\twang\t40000\n说了\tshuo le\t60000\n钢网\tgang wang\t2000\n",
    )
    .unwrap();
    let user_words = Dictionary::parse("钢网说了\tgang wang shuo le\t100\n").unwrap();
    let mut engine = Engine::new(dict).with_learner(Box::new(StaticUserWords(user_words)));

    engine.set_input("gangwangshuol");
    let texts: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .take(5)
        .map(|c| c.text)
        .collect();
    assert!(
        texts.iter().any(|text| text == "钢网说了"),
        "用户自造词仍应保留: {texts:?}"
    );
    assert!(
        texts.iter().take(2).any(|text| text == "刚忘说了"),
        "末尾落单声母下仅命中用户自造词时不得蒸发真整句「刚忘说了」: {texts:?}"
    );
}

#[test]
fn pick_char_does_not_penalize_lead_and_backspace_restores_skipped_penalty() {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct State {
        counts: HashMap<String, u32>,
        choices: HashMap<(String, String), u32>,
    }
    struct ObservableSkipLearner {
        words: Dictionary,
        state: Arc<Mutex<State>>,
    }
    impl Learner for ObservableSkipLearner {
        fn record(&mut self, candidate: &crate::Candidate) {
            *self
                .state
                .lock()
                .unwrap()
                .counts
                .entry(candidate.text.clone())
                .or_default() += 1;
        }
        fn unrecord(&mut self, text: &str) {
            if let Some(c) = self.state.lock().unwrap().counts.get_mut(text) {
                *c = c.saturating_sub(1);
            }
        }
        fn weight(&self, text: &str) -> u32 {
            self.state
                .lock()
                .unwrap()
                .counts
                .get(text)
                .copied()
                .unwrap_or(0)
        }
        fn record_choice(&mut self, input: &str, _reading: &str, text: &str) {
            *self
                .state
                .lock()
                .unwrap()
                .choices
                .entry((input.to_owned(), text.to_owned()))
                .or_default() += 1;
        }
        fn unrecord_choice(&mut self, input: &str, _reading: &str, text: &str) {
            if let Some(c) = self
                .state
                .lock()
                .unwrap()
                .choices
                .get_mut(&(input.to_owned(), text.to_owned()))
            {
                *c = c.saturating_sub(1);
            }
        }
        fn choice_weight(&self, input: &str, text: &str) -> u32 {
            self.state
                .lock()
                .unwrap()
                .choices
                .get(&(input.to_owned(), text.to_owned()))
                .copied()
                .unwrap_or(0)
        }
        fn user_words(&self) -> Option<&Dictionary> {
            Some(&self.words)
        }
        fn has_user_word(&self, text: &str) -> bool {
            text == "钢网说了"
        }
        fn penalize_skipped(&mut self, input: &str, text: &str) -> crate::engine::SkippedDelta {
            let mut state = self.state.lock().unwrap();
            let mut choice_delta = 0;
            let mut count_delta = 0;
            if let Some(c) = state.choices.get_mut(&(input.to_owned(), text.to_owned())) {
                let prev = *c;
                *c /= 2;
                choice_delta = prev - *c;
            }
            if let Some(w) = state.counts.get_mut(text) {
                let prev = *w;
                *w /= 2;
                count_delta = prev - *w;
            }
            crate::engine::SkippedDelta {
                choice_delta,
                count_delta,
                prev_last_used: 0,
            }
        }
        fn restore_skipped(&mut self, input: &str, text: &str, delta: crate::engine::SkippedDelta) {
            let mut state = self.state.lock().unwrap();
            if delta.choice_delta > 0 {
                *state
                    .choices
                    .entry((input.to_owned(), text.to_owned()))
                    .or_default() += delta.choice_delta;
            }
            if delta.count_delta > 0 {
                *state.counts.entry(text.to_owned()).or_default() += delta.count_delta;
            }
        }
    }

    let dict = Dictionary::parse(
        "刚\tgang\t50000\n忘\twang\t40000\n说了\tshuo le\t60000\n钢网\tgang wang\t2000\n",
    )
    .unwrap();
    let state = Arc::new(Mutex::new(State::default()));
    {
        let mut s = state.lock().unwrap();
        s.counts.insert("钢网说了".to_owned(), 4);
        s.choices
            .insert(("gangwangshuole".to_owned(), "钢网说了".to_owned()), 3);
    }
    let learner = ObservableSkipLearner {
        words: Dictionary::parse("钢网说了\tgang wang shuo le\t100\n").unwrap(),
        state: Arc::clone(&state),
    };
    let mut engine = Engine::new(dict).with_learner(Box::new(learner));

    // 1. 以词定字（pick_char）从首位词挑出首字：不得把首位词当「跳过」降权
    engine.set_input("gangwangshuole");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "钢网说了");
    let picked = engine.pick_char(&items[0], 0).unwrap();
    engine.commit(&picked);
    {
        let s = state.lock().unwrap();
        assert_eq!(
            s.choices
                .get(&("gangwangshuole".to_owned(), "钢网说了".to_owned())),
            Some(&3),
            "以词定字不应触发 Skip Decay"
        );
        assert_eq!(s.counts.get("钢网说了"), Some(&4));
    }

    // 2. 误选第 2 位「刚忘说了」触发降权后，立刻退格删掉并重选回「钢网说了」，原权重应完整还原
    engine.clear();
    engine.set_input("gangwangshuole");
    let items = engine.query().unwrap().candidates.items;
    let lead = items[0].clone();
    let second = items.into_iter().find(|c| c.text == "刚忘说了").unwrap();
    engine.commit(&second);
    {
        let s = state.lock().unwrap();
        assert_eq!(
            s.choices
                .get(&("gangwangshuole".to_owned(), "钢网说了".to_owned())),
            Some(&1)
        );
        assert_eq!(s.counts.get("钢网说了"), Some(&2));
    }
    for _ in 0..4 {
        engine.note_backspace();
    }
    engine.set_input("gangwangshuole");
    let _ = engine.query().unwrap();
    engine.commit(&lead);
    {
        let s = state.lock().unwrap();
        // 还原回 3 再加上本次选回 +1 = 4；词频还原回 4 再 +1 = 5
        assert_eq!(
            s.choices
                .get(&("gangwangshuole".to_owned(), "钢网说了".to_owned())),
            Some(&4),
            "退格撤回后被误扣的选择权重应精确还原"
        );
        assert_eq!(
            s.counts.get("钢网说了"),
            Some(&5),
            "退格撤回后被误扣的词频应精确还原"
        );
    }
}
