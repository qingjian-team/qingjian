//! 云联想 / 问字 / 翻译请求。

mod mixed;
mod trigger;

use super::*;

#[test]
fn legacy_and_manual_triggers_keep_distinct_waiting_modes() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted: submitted.clone(),
        replies: Vec::new(),
        sentence: false,
    }));
    engine.set_input("kaifa");
    assert!(engine.request_prediction(None, &[]).is_some());
    assert!(engine.request_manual_prediction(None, &[]).is_some());
    let requests = submitted.borrow();
    assert!(!requests[0].manual);
    assert!(requests[1].manual);
}

#[test]
fn question_mode_asks_the_cloud_and_shows_answers_unvalidated() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let answer = CloudWord {
        text: "森".into(),
        syllables: Vec::new(),
        reading: Some("sēn".into()),
    };
    let restated = CloudWord {
        text: "木木木是什么字".into(),
        syllables: Vec::new(),
        reading: None,
    };
    let predictor = EchoPredictor {
        submitted: submitted.clone(),
        replies: vec![Prediction {
            sequence: 1,
            words: vec![restated, answer],
            sentence: None,
        }],
        sentence: true,
    };
    let mut engine = self::engine().with_predictor(Box::new(predictor));
    // 缺省 `?` 不是入口：开了开关才进问字
    assert!(!engine.takes_question_mark());
    engine.set_mode_keys(ModeKeys {
        question_mark: true,
        ..ModeKeys::default()
    });
    assert!(engine.takes_question_mark());
    engine.push('?');
    assert!(engine.bare_question());
    assert!(engine.question_mode());
    for c in "mumumu".chars() {
        engine.push(c);
    }
    assert!(!engine.bare_question());
    let query = engine.query().unwrap();
    // 本地先按部件读音拆出 森，云端照样问
    assert_eq!(query.candidates.items[0].text, "森");
    assert_eq!(query.marked_text(), "?mu'mu'mu");
    assert_eq!(query.marked_cursor(), 9);

    assert_eq!(engine.request_prediction(None, &[]), Some(1));
    let request = submitted.borrow()[0].clone();
    assert_eq!(request.kind, PredictionKind::Question);
    assert_eq!(request.pinyin, "mu'mu'mu");
    assert_eq!(request.letters, "mumumu");
    assert!(!request.want_sentence);

    // 答案的拼音与敲的字母对不上，但问字模式不校验；复述问题的「答案」剔掉
    let prediction = engine.poll_prediction().unwrap();
    assert_eq!(prediction.words.len(), 1);
    assert_eq!(prediction.words[0].text, "森");
    let answer = prediction
        .words
        .into_iter()
        .next()
        .unwrap()
        .into_candidate();
    assert_eq!(answer.reading.as_deref(), Some("sēn"));
    assert_eq!(engine.commit(&answer), "森");
    assert!(engine.composition().is_empty());
}

#[test]
fn prediction_request_trims_context_and_only_fires_while_composing() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted: submitted.clone(),
        replies: Vec::new(),
        sentence: true,
    }));
    engine.set_input("kaifa");
    let query = engine.query().unwrap();
    let surrounding = SurroundingText {
        before: "我们今天一起来".into(),
        after: "吧，好不好".into(),
    };
    let sequence = engine.request_prediction(Some(surrounding), &query.candidates.items);
    assert_eq!(sequence, Some(1));
    let request = submitted.borrow()[0].clone();
    assert_eq!(request.before, "天一起来");
    assert_eq!(request.after, "吧，");
    assert_eq!(request.pinyin, "kai'fa");
    assert_eq!(request.letters, "kaifa");
    assert_eq!(request.syllables, 2);
    assert_eq!(request.candidates[0], "开发");
    assert_eq!(request.max_items, 2);
    assert!(request.want_sentence);

    // 拼音太短不发
    engine.set_input("k");
    assert_eq!(engine.request_prediction(None, &[]), None);
    engine.set_input("kaifa");
    // 没有应用上下文也照发：词候选和整句都只靠拼音；本地历史不进请求
    let kaifa = query.candidates.items[0].clone();
    engine.commit(&kaifa);
    engine.punctuate('.');
    engine.set_input("kaifa");
    assert_eq!(engine.request_prediction(None, &[]), Some(3));
    let request = submitted.borrow()[1].clone();
    assert!(request.before.is_empty());
    assert!(request.want_sentence);
    // 上屏之后不联想
    engine.clear();
    assert_eq!(engine.request_prediction(None, &[]), None);
}

/// 简拼（半数以上音节是缩写）只问整句补全：模型按声母凑出来的词大多是生造词（复合语气、符号映射）。
#[test]
fn abbreviated_input_only_asks_for_the_sentence() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted: submitted.clone(),
        replies: Vec::new(),
        sentence: true,
    }));
    engine.set_input("zhsh");
    let query = engine.query().unwrap();
    assert_eq!(
        engine.request_prediction(None, &query.candidates.items),
        Some(1)
    );
    let request = submitted.borrow()[0].clone();
    assert_eq!(request.letters, "zhsh");
    assert_eq!(request.max_items, 0, "简拼不该要词");
    assert!(request.want_sentence, "整句补全照常要");

    // 完整拼音照常要词
    engine.set_input("zhongshi");
    let query = engine.query().unwrap();
    assert_eq!(
        engine.request_prediction(None, &query.candidates.items),
        Some(2)
    );
    let request = submitted.borrow()[1].clone();
    assert_eq!(request.max_items, 2);
    assert!(request.want_sentence);
}

#[test]
fn cursor_in_the_middle_scopes_candidates_and_prediction_to_the_left_part() {
    let mut engine = engine();
    engine.set_input("kaifazhe");
    for _ in 0..3 {
        engine.move_cursor_left();
    }
    // kaifa|zhe：候选只看 kaifa（与单独打 kaifa 一样），zhe 只画出来
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "开发");
    assert_eq!(query.marked_text(), "kai'fa'zhe");
    assert_eq!(query.marked_cursor(), 6);

    // 选了 开发 后剩 zhe（开发 留在组句里），光标落到末尾，接着打就是往后加
    let kaifa = query.candidates.items[0].clone();
    assert_eq!(engine.commit(&kaifa), "");
    assert_eq!(engine.held_text(), "开发");
    assert_eq!(engine.composition().text(), "zhe");
    assert_eq!(engine.composition().cursor(), 3);

    // 光标在开头时按整段算
    engine.set_input("kaifa");
    engine.move_cursor_home();
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "开发");
}

#[test]
fn prediction_request_uses_the_scope_only() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let predictor = EchoPredictor {
        submitted: submitted.clone(),
        replies: Vec::new(),
        sentence: false,
    };
    let mut engine = engine().with_predictor(Box::new(predictor));
    engine.set_input("kaifazhe");
    for _ in 0..3 {
        engine.move_cursor_left();
    }
    assert_eq!(engine.request_prediction(None, &[]), Some(1));
    let request = submitted.borrow()[0].clone();
    assert_eq!(request.pinyin, "kai'fa");
    assert_eq!(request.letters, "kaifa");
    assert_eq!(request.syllables, 2);
}

#[test]
fn stale_predictions_are_dropped_and_accept_clears_composition() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted,
        sentence: false,
        replies: vec![
            Prediction {
                sequence: 2,
                words: vec![
                    cloud("开花", &["kai", "hua"]),
                    cloud("凯发", &["kai", "fa"]),
                ],
                sentence: Some("开发输入法".into()),
            },
            Prediction {
                sequence: 1,
                words: Vec::new(),
                sentence: Some("旧结果".into()),
            },
        ],
    }));
    engine.set_input("kaifa");
    engine.request_prediction(None, &[]);
    engine.request_prediction(None, &[]);
    let prediction = engine.poll_prediction().unwrap();
    assert_eq!(prediction.sequence, 2);
    assert_eq!(prediction.sentence.as_deref(), Some("开发输入法"));
    // 开花 的拼音对不上 kaifa，被过滤
    assert_eq!(prediction.words, [cloud("凯发", &["kai", "fa"])]);
    assert_eq!(engine.poll_prediction(), None);

    // 取消后连当前序号的结果也不要
    engine.request_prediction(None, &[]);
    engine.cancel_prediction();
    assert_eq!(engine.poll_prediction(), None);

    assert_eq!(engine.accept_prediction("开发输入法"), "开发输入法");
    assert!(engine.composition().is_empty());
    assert_eq!(engine.history().text(), "开发输入法");
}

#[test]
fn cloud_words_tolerate_typos_but_not_unrelated_words() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted,
        sentence: false,
        replies: vec![Prediction {
            sequence: 1,
            words: vec![
                cloud("这个东西吗", &["zhe", "ge", "dong", "xi", "ma"]),
                cloud("知道", &["zhi", "dao"]),
            ],
            sentence: None,
        }],
    }));
    engine.set_input("zhgdoima");
    engine.request_prediction(None, &[]);
    let prediction = engine.poll_prediction().unwrap();
    assert_eq!(
        prediction.words,
        [cloud("这个东西吗", &["zhe", "ge", "dong", "xi", "ma"])]
    );
    // 云端词上屏吃掉整段（按音节对不上的）拼音
    let word = Candidate {
        text: "这个东西吗".into(),
        kind: CandidateKind::Cloud,
        syllables: prediction.words[0].syllables.clone(),
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    };
    assert_eq!(engine.commit(&word), "这个东西吗");
    assert!(engine.composition().is_empty());
}

#[test]
fn cloud_words_are_validated_against_abbreviated_pinyin() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted,
        sentence: false,
        replies: vec![Prediction {
            sequence: 1,
            words: vec![
                cloud("账套", &["zhang", "tao"]),
                cloud("张涛涛", &["zhang", "tao", "tao"]),
                cloud("知道", &["zhi", "dao"]),
                cloud("不是音节", &["zx", "tq", "a", "b"]),
            ],
            sentence: None,
        }],
    }));
    engine.set_input("zt");
    engine.request_prediction(None, &[]);
    let prediction = engine.poll_prediction().unwrap();
    assert_eq!(prediction.words, [cloud("账套", &["zhang", "tao"])]);
}

#[test]
fn accepted_sentence_completion_feeds_the_personal_ngram_and_can_be_retracted() {
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let mut engine = Engine::new(Dictionary::parse(SAMPLE).unwrap())
        .with_language_model(Box::new(SentenceModel))
        .with_learner(Box::new(WordLearner {
            shared: shared.clone(),
            ..WordLearner::default()
        }));
    engine.set_input("kaifa");
    assert_eq!(
        engine.accept_prediction("开发输入法很好用。"),
        "开发输入法很好用。"
    );
    {
        let ngram = &shared.lock().unwrap().1;
        assert_eq!(ngram.pair(None, "开发"), 1);
        assert_eq!(ngram.pair(Some("开发"), "输入法"), 1);
        assert_eq!(ngram.pair(Some("输入法"), "很"), 1);
        assert_eq!(ngram.pair(Some("很"), "好用"), 1);
    }
    // 句尾是句号：下一个词按句首记
    assert_eq!(engine.chain.previous(), None);

    // 整句退格删光、同一段拼音重新选词：撤销这句记的转移
    for _ in 0.."开发输入法很好用。".chars().count() {
        engine.note_backspace();
    }
    engine.set_input("kaifa");
    let query = engine.query().unwrap();
    let first = query.candidates.items[0].clone();
    engine.commit(&first);
    let ngram = &shared.lock().unwrap().1;
    assert_eq!(ngram.pair(Some("开发"), "输入法"), 0);
    assert_eq!(ngram.pair(Some("很"), "好用"), 0);
}

#[test]
fn accepted_sentence_completion_is_learned_as_a_user_word_and_can_be_retracted() {
    struct KaifangModel;

    impl LanguageModel for KaifangModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            match word {
                "开发" => Some(-5.0),
                "开放" => Some(-5.5),
                _ => None,
            }
        }
    }

    let dict =
        "开发\tkai fa\t9000\n开放\tkai fang\t20000\n开\tkai\t20000\n发\tfa\t9000\n放\tfang\t8000\n";
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let mut engine = Engine::new(Dictionary::parse(dict).unwrap())
        .with_language_model(Box::new(KaifangModel))
        .with_learner(Box::new(WordLearner {
            shared: shared.clone(),
            ..WordLearner::default()
        }));
    engine.set_input("kaifa");
    assert_eq!(engine.accept_prediction("开发开放"), "开发开放");
    // 敲的 kaifa 只是开头：整句按反查出的整句读音学成用户词，与本地整句同一条回灌路
    assert_eq!(shared.lock().unwrap().0, ["开发开放"]);

    engine.set_input("kaifakaifang");
    let first = &engine.query().unwrap().candidates.items[0];
    assert_eq!(first.text, "开发开放");
    assert_eq!(first.kind, CandidateKind::Chinese);
    engine.set_input("kfkf");
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .any(|c| c.text == "开发开放" && c.kind == CandidateKind::Chinese)
    );

    // 整句退格删光、同一段拼音改选别的词：学成的用户词一并退掉
    for _ in 0.."开发开放".chars().count() {
        engine.note_backspace();
    }
    engine.set_input("kaifa");
    let query = engine.query().unwrap();
    let first = query.candidates.items[0].clone();
    assert_eq!(first.text, "开发");
    engine.commit(&first);
    engine.set_input("kaifakaifang");
    // 整句转换本身还能拼出这句（Sentence），但学成的用户词（Chinese）必须已经退掉
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|c| !(c.text == "开发开放" && c.kind == CandidateKind::Chinese))
    );
}

#[test]
fn question_key_answers_code_points_locally_and_keeps_question_mark_alias() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted: submitted.clone(),
        replies: Vec::new(),
        sentence: false,
    }));
    engine.set_input("u4e00");
    assert!(engine.question_mode());
    assert!(engine.unicode_entry());
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "一");
    assert_eq!(query.candidates.items[0].kind, CandidateKind::Shortcut);
    assert_eq!(query.tail, "u4e00");
    // 码点本地就答，不问云端
    assert!(
        engine
            .request_prediction(None, &query.candidates.items)
            .is_none()
    );
    assert!(submitted.borrow().is_empty());

    engine.set_input("usangemu");
    assert!(engine.question_mode());
    assert!(!engine.unicode_entry());
    let query = engine.query().unwrap();
    assert!(query.candidates.items.is_empty());
    let body = query.tail.strip_prefix('u').unwrap().to_owned();
    assert!(!body.is_empty());

    // `?` 缺省不是入口：`?sangemu` 是英文直输段而不是问题
    engine.set_input("?sangemu");
    assert!(!engine.question_mode() && engine.raw_mode());
    // 开了开关才是别名：同一个问题、同样的切分，只是前缀不同
    engine.set_mode_keys(ModeKeys {
        question_mark: true,
        ..ModeKeys::default()
    });
    assert!(engine.question_mode());
    assert_eq!(engine.query().unwrap().tail, format!("?{body}"));

    // 换成 i 问字、v 表达式后 u 就是普通字母
    engine.set_mode_keys(ModeKeys {
        expression: 'v',
        question: 'i',
        question_mark: false,
    });
    engine.set_input("u4e00");
    assert!(!engine.question_mode());
    engine.set_input("i4e00");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "一");
    // 非法组合退回缺省
    engine.set_mode_keys(ModeKeys {
        expression: 'u',
        question: 'u',
        question_mark: false,
    });
    assert_eq!(engine.mode_keys(), ModeKeys::default());
}

#[test]
fn question_mode_falls_back_to_an_english_word_and_skips_the_cloud() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine()
        .with_english(WordList::parse("unchanged\tunchanged\t500\n").unwrap())
        .with_predictor(Box::new(EchoPredictor {
            submitted: submitted.clone(),
            replies: Vec::new(),
            sentence: false,
        }));
    // u 开头的英文词：问字模式里本地给词，不当成问题发云端
    engine.set_input("unchanged");
    assert!(engine.question_mode());
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items.len(), 1);
    assert_eq!(query.candidates.items[0].text, "unchanged");
    assert_eq!(query.candidates.items[0].kind, CandidateKind::English);
    assert_eq!(query.tail, "unchanged");
    assert!(
        engine
            .request_prediction(None, &query.candidates.items)
            .is_none()
    );
    assert!(submitted.borrow().is_empty());
    assert_eq!(
        engine.commit(&query.candidates.items[0].clone()),
        "unchanged"
    );
    assert!(engine.composition().is_empty());

    // 词表不命中仍是问字：本地零候选、问题发云端（序号在入口就递增，此时是 2）
    engine.set_input("usangemu");
    assert!(engine.question_mode());
    let query = engine.query().unwrap();
    assert!(query.candidates.items.is_empty());
    assert_eq!(
        engine.request_prediction(None, &query.candidates.items),
        Some(2)
    );
    assert_eq!(submitted.borrow()[0].kind, PredictionKind::Question);

    // 码点比英文词优先（词表里恰好有个「一」也不影响）
    engine.set_input("u4e00");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "一");
    assert_eq!(query.candidates.items[0].kind, CandidateKind::Shortcut);
}

#[test]
fn committing_a_cloud_word_learns_it_and_it_ranks_first_next_time() {
    let mut engine = engine().with_learner(Box::new(WordLearner::default()));
    engine.set_input("zt");
    assert!(engine.query().unwrap().candidates.items.is_empty());
    let word = Candidate {
        text: "账套".into(),
        kind: CandidateKind::Cloud,
        syllables: vec!["zhang".into(), "tao".into()],
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    };
    assert_eq!(engine.commit(&word), "账套");
    assert!(engine.composition().is_empty());

    engine.set_input("zhangtao");
    let all = texts_of(&engine);
    assert_eq!(all[0], "账套");
    engine.set_input("zt");
    assert_eq!(texts_of(&engine)[0], "账套");

    // 词库里已有的云端词不重复记
    engine.set_input("kaifa");
    let mut kaifa = engine.query().unwrap().candidates.items[0].clone();
    kaifa.kind = CandidateKind::Cloud;
    engine.commit(&kaifa);
    engine.set_input("kaifa");
    assert_eq!(texts_of(&engine).iter().filter(|t| *t == "开发").count(), 1);
}

#[test]
fn traditional_mode_preserves_original_text_across_queries() {
    let mut engine = engine()
        .with_predictor(Box::new(EchoPredictor {
            submitted: std::rc::Rc::new(std::cell::RefCell::new(Vec::new())),
            sentence: false,
            replies: vec![Prediction {
                sequence: 1,
                words: vec![cloud("凯发", &["kai", "fa"])],
                sentence: None,
            }],
        }))
        .with_learner(Box::new(WordLearner::default()));

    engine.set_traditional(crate::TraditionalVariant::Taiwan);
    engine.set_input("kaifa");
    engine.request_prediction(None, &[]);
    let prediction = engine.poll_prediction().unwrap();
    let cloud_text = prediction.words[0].text.clone();

    engine.query().unwrap(); // 第二次 query() 不应清空云端词的映射

    let word = Candidate {
        text: cloud_text,
        kind: CandidateKind::Cloud,
        syllables: vec!["kai".into(), "fa".into()],
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    };
    assert_eq!(engine.commit(&word), "凱發");
    // 检查词库里学到的是简体「凯发」
    assert!(engine.learner().weight("凯发") > 0);
    assert_eq!(engine.learner().weight("凱發"), 0);
}

#[test]
fn cloud_words_are_learned_with_the_typed_reading_when_it_fits() {
    let mut engine = engine().with_learner(Box::new(WordLearner::default()));
    let cloud_word = |text: &str, syllables: &[&str]| Candidate {
        text: text.into(),
        kind: CandidateKind::Cloud,
        syllables: syllables.iter().map(|s| (*s).to_owned()).collect(),
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    };
    let has = |engine: &Engine, text: &str| texts_of(engine).iter().any(|t| t == text);
    // 模型把 先 的读音给成了 xia：敲的 kaixian 切得开、每个音节都是那个字的读音，按敲的学
    engine.set_input("kaixian");
    engine.commit(&cloud_word("开先", &["kai", "xia"]));
    engine.set_input("kaixian");
    assert!(has(&engine, "开先"));
    let user = engine.learner().user_words().unwrap();
    assert!(
        user.lookup(&["kai", "xian"], false)
            .iter()
            .any(|m| m.exact && m.text == "开先")
    );
    assert!(!user.lookup(&["kai", "xia"], false).iter().any(|m| m.exact));
    // 敲错了（kaixan 切不开）：模型的读音每个字都对得上，按模型的学
    engine.set_input("kaixan");
    engine.commit(&cloud_word("开想", &["kai", "xiang"]));
    engine.set_input("kaixiang");
    assert!(has(&engine, "开想"));
    // 敲错了、模型的读音又不是这个字的：不学
    engine.set_input("xiangxan");
    engine.commit(&cloud_word("想先", &["xiang", "xia"]));
    let user = engine.learner().user_words().unwrap();
    for reading in [["xiang", "xia"], ["xiang", "xian"]] {
        assert!(
            user.lookup(&reading, false)
                .iter()
                .all(|m| m.text != "想先")
        );
    }
}

#[test]
fn no_predictor_never_requests() {
    let mut engine = engine();
    assert!(!engine.prediction_enabled());
    engine.set_input("kaifa");
    assert_eq!(engine.request_prediction(None, &[]), None);
}

#[test]
fn translation_requests_carry_the_text_and_target_language() {
    use std::sync::{Arc, Mutex};
    struct Recorder(Arc<Mutex<Vec<PredictionRequest>>>);
    impl Predictor for Recorder {
        fn policy(&self) -> PredictionPolicy {
            PredictionPolicy::default()
        }
        fn submit(&mut self, request: PredictionRequest) {
            self.0.lock().unwrap().push(request);
        }
        fn poll(&mut self) -> Option<Prediction> {
            None
        }
    }
    let sent = Arc::new(Mutex::new(Vec::new()));
    let mut engine = Engine::new(Dictionary::parse(SAMPLE).unwrap())
        .with_predictor(Box::new(Recorder(sent.clone())));
    assert!(engine.request_translation("  ").is_none());
    let sequence = engine.request_translation("我想去吃饭").unwrap();
    let requests = sent.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].sequence, sequence);
    assert_eq!(requests[0].kind, PredictionKind::Translate);
    assert_eq!(requests[0].text, "我想去吃饭");
    assert_eq!(requests[0].target_language, "en");
    drop(requests);
    // 外文选区译回中文
    engine.request_translation("I want to eat.").unwrap();
    assert_eq!(sent.lock().unwrap()[1].target_language, "zh");
    assert!(sent.lock().unwrap()[1].source_language.is_empty());

    // 指定双向语言对（不依赖学习语言）
    assert!(
        engine
            .request_translation_between("hello", Language::English, Language::English)
            .is_none()
    );
    engine
        .request_translation_between("hello", Language::English, Language::Japanese)
        .unwrap();
    let pair = &sent.lock().unwrap()[2];
    assert_eq!(pair.source_language, "en");
    assert_eq!(pair.target_language, "ja");
}

#[test]
fn translation_does_not_discard_the_current_composition_prediction() {
    let submitted = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let mut engine = engine().with_predictor(Box::new(EchoPredictor {
        submitted,
        sentence: true,
        // EchoPredictor 从末尾取结果，所以先返回翻译、再返回组句请求。
        replies: vec![
            Prediction {
                sequence: 1,
                words: Vec::new(),
                sentence: Some("开发输入法".into()),
            },
            Prediction {
                sequence: 2,
                words: Vec::new(),
                sentence: Some("I want to develop.".into()),
            },
        ],
    }));
    engine.set_input("xiangkaifa");
    let candidates = engine.query().unwrap().candidates.items;
    assert_eq!(engine.request_prediction(None, &candidates), Some(1));
    assert_eq!(engine.request_translation("想开发"), Some(2));

    assert_eq!(
        engine.poll_prediction().unwrap().sentence.as_deref(),
        Some("I want to develop.")
    );
    assert_eq!(
        engine.poll_prediction().unwrap().sentence.as_deref(),
        Some("开发输入法")
    );
}

#[test]
fn bare_question_restores_punctuation_once_in_each_mode() {
    for (english, full_width, expected) in [
        (false, false, "?"),
        (false, true, "？"),
        (true, false, "?"),
        (true, true, "?"),
    ] {
        let mut engine = engine();
        engine.set_full_width_punctuation(full_width);
        engine.push('?');
        assert_eq!(
            engine.restore_bare_question(english).as_deref(),
            Some(expected)
        );
        assert!(engine.composition().is_empty());
        assert_eq!(engine.history().text(), expected);
        assert_eq!(engine.passthrough_pending, expected);
        assert_eq!(engine.restore_bare_question(english), None);
        assert_eq!(engine.history().text(), expected);
        assert_eq!(engine.passthrough_pending, expected);
    }
}

#[test]
fn restoring_question_preserves_other_compositions() {
    for input in ["", "nihao", "?nihao"] {
        let mut engine = engine();
        engine.set_input(input);
        assert_eq!(engine.restore_bare_question(false), None);
        assert_eq!(engine.composition().text(), input);
        assert!(engine.history().text().is_empty());
        assert!(engine.passthrough_pending.is_empty());
    }
}
