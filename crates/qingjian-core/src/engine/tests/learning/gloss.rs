//! 译词标注、释义兜底学习、新学译词标记与双向译文关闭测试。

use super::super::*;

#[test]
fn missing_glosses_are_requested_on_commit_and_learned_when_they_arrive() {
    let filler = MemoryFiller::default();
    let requested = filler.requested.clone();
    let ready = filler.ready.clone();
    let mut engine = engine()
        .with_translator(Box::new(LearningTranslator::default()))
        .with_gloss_filler(Box::new(filler));
    // 开发 有释义，不问；开放 没有，上屏后问
    for input in ["kaifa", "kaifang"] {
        engine.set_input(input);
        let query = engine.query().unwrap();
        let candidate = query.candidates.items[0].clone();
        engine.commit(&candidate);
    }
    assert_eq!(*requested.lock().unwrap(), vec!["开放".to_owned()]);
    assert_eq!(engine.poll_glosses(), 0);
    let translation = Translation::new(
        Language::English,
        vec![Sense {
            part_of_speech: Some(PartOfSpeech::Adjective),
            text: "open".into(),
            reading: None,
            fresh: false,
            pronunciation: None,
        }],
    );
    ready.lock().unwrap().push(FilledGloss {
        word: "开放".into(),
        translation: translation.clone(),
    });
    // 语言对不上的丢掉
    ready.lock().unwrap().push(FilledGloss {
        word: "开放".into(),
        translation: Translation::new(Language::Japanese, Vec::new()),
    });
    assert_eq!(engine.poll_glosses(), 1);
    engine.set_input("kaifang");
    let mut query = engine.query().unwrap();
    engine.annotate(&mut query.candidates);
    assert_eq!(
        query.candidates.items[0]
            .translation
            .as_ref()
            .unwrap()
            .senses()[0]
            .text,
        "open"
    );
    // 没有释义兜底时不问
    let mut plain = Engine::new(Dictionary::parse(SAMPLE).unwrap())
        .with_translator(Box::new(LearningTranslator::default()));
    plain.set_input("kaifang");
    let candidate = plain.query().unwrap().candidates.items[0].clone();
    plain.commit(&candidate);
}

#[test]
fn fresh_translations_are_marked_until_seen_enough_times_at_commit() {
    let book = Arc::new(Mutex::new(HashMap::new()));
    let mut engine = engine()
        .with_translator(Box::new(FixedTranslator))
        .with_vocabulary_tracker(Box::new(MemoryVocabulary(book.clone())));
    let key = (Language::English, "develop".to_owned());
    for round in 0..FRESH_UNTIL {
        engine.set_input("kaifa");
        let mut query = engine.query().unwrap();
        engine.annotate(&mut query.candidates);
        let kaifa = query.candidates.items[0].clone();
        assert_eq!(kaifa.text, "开发");
        assert!(
            kaifa.translation.as_ref().unwrap().senses()[0].fresh,
            "第 {round} 轮还该标生词"
        );
        // 画出来只是记下当前页，上屏那一刻才算看到
        engine.note_displayed(query.candidates.items.iter());
        let before = if round == 0 {
            None
        } else {
            Some((round, round, 0))
        };
        assert_eq!(book.lock().unwrap().get(&key).copied(), before);
        engine.commit(&kaifa);
        assert_eq!(
            book.lock().unwrap().get(&key).copied(),
            Some((round + 1, round + 1, 0))
        );
    }
    engine.set_input("kaifa");
    let mut query = engine.query().unwrap();
    engine.annotate(&mut query.candidates);
    let kaifa = query.candidates.items[0].clone();
    assert!(!kaifa.translation.as_ref().unwrap().senses()[0].fresh);
    // 直接打出译词算「用过」
    engine.note_displayed(query.candidates.items.iter());
    assert_eq!(
        engine.commit_translation(&kaifa, 0).as_deref(),
        Some("develop")
    );
    assert_eq!(
        book.lock().unwrap().get(&key).copied(),
        Some((FRESH_UNTIL + 1, FRESH_UNTIL + 1, 1))
    );
    // 没有词汇记录时不标生词
    let mut plain =
        Engine::new(Dictionary::parse(SAMPLE).unwrap()).with_translator(Box::new(FixedTranslator));
    plain.set_input("kaifa");
    let mut query = plain.query().unwrap();
    plain.annotate(&mut query.candidates);
    assert!(
        !query.candidates.items[0]
            .translation
            .as_ref()
            .unwrap()
            .senses()[0]
            .fresh
    );
}

#[test]
fn committing_the_translation_learns_the_word_and_returns_the_gloss() {
    struct KaifaTranslator;
    impl Translator for KaifaTranslator {
        fn language(&self) -> Language {
            Language::Japanese
        }
        fn translate(&self, text: &str) -> Option<Translation> {
            (text == "开发").then(|| {
                Translation::new(
                    Language::Japanese,
                    vec![Sense {
                        part_of_speech: Some(PartOfSpeech::Verb),
                        text: "開発する".into(),
                        reading: Some("かいはつする".into()),
                        fresh: false,
                        pronunciation: None,
                    }],
                )
            })
        }
    }
    let mut engine = engine()
        .with_translator(Box::new(KaifaTranslator))
        .with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_input("kaifazhe");
    let mut query = engine.query().unwrap();
    engine.annotate(&mut query.candidates);
    let kaifa = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .cloned()
        .unwrap();
    assert_eq!(
        engine.commit_translation(&kaifa, 0).as_deref(),
        Some("開発する")
    );
    // 拼音按候选消耗，剩下的接着组句；这个词记了学习
    assert_eq!(engine.composition().text(), "zhe");
    assert_eq!(engine.learner().weight("开发"), 1);
    // 没有译文的候选不动
    let zhe = Candidate {
        text: "者".into(),
        kind: CandidateKind::Chinese,
        syllables: vec!["zhe".into()],
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    };
    assert_eq!(engine.commit_translation(&zhe, 0), None);
    assert_eq!(engine.composition().text(), "zhe");
}

#[test]
fn annotate_fills_only_known_words() {
    let mut engine = engine().with_translator(Box::new(FixedTranslator));
    engine.set_input("kaifa");
    let mut query = engine.query().unwrap();
    assert!(
        query
            .candidates
            .items
            .iter()
            .all(|c| c.translation.is_none())
    );
    let report = engine.annotate(&mut query.candidates);
    assert_eq!(report.hits, 1);
    assert_eq!(report.total, 5);
    assert_eq!(
        query.candidates.items[0]
            .translation
            .as_ref()
            .unwrap()
            .senses()[0]
            .text,
        "develop"
    );
}

#[test]
fn no_translator_also_silences_english_to_chinese_glosses() {
    struct EnglishToChinese;
    impl Translator for EnglishToChinese {
        fn language(&self) -> Language {
            Language::Chinese
        }

        fn translate(&self, text: &str) -> Option<Translation> {
            (text == "hello").then(|| {
                Translation::new(
                    Language::Chinese,
                    vec![Sense {
                        part_of_speech: None,
                        text: "你好".to_owned(),
                        reading: None,
                        pronunciation: None,
                        fresh: false,
                    }],
                )
            })
        }
    }

    let mut engine = engine()
        .with_english(qingjian_dictionary::WordList::parse("hello\thello\t500\n").unwrap())
        .with_translator(Box::new(FixedTranslator))
        .with_english_translator(Box::new(EnglishToChinese));

    let check = |engine: &mut Engine, expect_gloss: bool| {
        engine.set_input("kaifa");
        let mut zh = engine.query().unwrap();
        engine.annotate(&mut zh.candidates);
        let kaifa = zh
            .candidates
            .items
            .iter()
            .find(|c| c.text == "开发")
            .unwrap();
        assert_eq!(kaifa.translation.is_some(), expect_gloss);

        engine.set_input("hello");
        let mut en = engine.query().unwrap();
        engine.annotate(&mut en.candidates);
        let hello = en
            .candidates
            .items
            .iter()
            .find(|c| c.kind == CandidateKind::English && c.text == "hello")
            .unwrap();
        assert_eq!(hello.translation.is_some(), expect_gloss);
    };

    check(&mut engine, true);
    engine.set_translator(Box::new(crate::NoTranslator));
    check(&mut engine, false);
    engine.set_translator(Box::new(FixedTranslator));
    check(&mut engine, true);
}
