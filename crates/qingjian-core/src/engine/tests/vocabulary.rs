//! 生词本：上屏带译词的词，那句话写完时交出整句当例句；每次上屏有学习语言说法的中文记一次相遇。

use super::*;

type Examples = Arc<Mutex<Vec<(String, String, String)>>>;

type Encounters = Arc<Mutex<Vec<Encounter>>>;

/// 只收例句与相遇的词汇记录。
#[derive(Default)]
struct ExampleBook(Examples, Encounters);

impl VocabularyTracker for ExampleBook {
    fn exposures(&self, _language: Language, _word: &str) -> u32 {
        0
    }

    fn record_exposure(&mut self, _language: Language, _word: &str) {}

    fn record_commit(&mut self, _language: Language, _word: &str, _used: bool) {}

    fn record_encounter(&mut self, encounter: &Encounter) {
        self.1.lock().unwrap().push(encounter.clone());
    }

    fn record_example(&mut self, _language: Language, word: &str, source: &str, example: &str) {
        self.0
            .lock()
            .unwrap()
            .push((word.to_owned(), source.to_owned(), example.to_owned()));
    }
}

fn pick(engine: &mut Engine, input: &str, text: &str) {
    engine.set_input(input);
    let mut query = engine.query().unwrap();
    engine.annotate(&mut query.candidates);
    let candidate = query
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == text)
        .unwrap();
    engine.commit(&candidate);
}

#[test]
fn a_translated_word_gets_the_sentence_it_was_typed_in() {
    let examples = Examples::default();
    let mut engine = engine()
        .with_translator(Box::new(FixedTranslator))
        .with_vocabulary_tracker(Box::new(ExampleBook(
            examples.clone(),
            Encounters::default(),
        )));
    pick(&mut engine, "xian", "先");
    pick(&mut engine, "kaifa", "开发");
    assert!(examples.lock().unwrap().is_empty(), "句子还没写完");
    assert_eq!(engine.punctuate('.'), Some("。"));
    assert_eq!(
        *examples.lock().unwrap(),
        [(
            "develop".to_owned(),
            "开发".to_owned(),
            "先开发。".to_owned()
        )]
    );

    // 换了应用：没打句号也算这句写完
    pick(&mut engine, "kaifa", "开发");
    pick(&mut engine, "xia", "下");
    engine.break_chain();
    assert_eq!(examples.lock().unwrap()[1].2, "开发下");
}

#[test]
fn private_input_leaves_no_example() {
    let examples = Examples::default();
    let mut engine = engine()
        .with_translator(Box::new(FixedTranslator))
        .with_vocabulary_tracker(Box::new(ExampleBook(
            examples.clone(),
            Encounters::default(),
        )));
    pick(&mut engine, "kaifa", "开发");
    // 词还在等句子写完时进了密码框：等着的那句扔掉，密码框里打的也不接上
    engine.set_private(true);
    pick(&mut engine, "kaifa", "开发");
    engine.punctuate('.');
    engine.set_private(false);
    pick(&mut engine, "xian", "先");
    engine.punctuate('.');
    assert!(examples.lock().unwrap().is_empty());
}

/// 记下要翻的整段，翻译结果由测试塞进去。
#[derive(Default)]
struct PhraseFiller {
    asked: Arc<Mutex<Vec<String>>>,

    done: Arc<Mutex<Vec<Encounter>>>,
}

impl GlossFiller for PhraseFiller {
    fn request(&mut self, _language: Language, _word: &str) {}

    fn poll(&mut self) -> Vec<FilledGloss> {
        Vec::new()
    }

    fn translate(&mut self, _language: Language, text: &str) {
        self.asked.lock().unwrap().push(text.to_owned());
    }

    fn poll_translations(&mut self) -> Vec<Encounter> {
        std::mem::take(&mut *self.done.lock().unwrap())
    }
}

#[test]
fn commits_with_a_translation_become_encounters_and_sentences_go_to_the_cloud() {
    let encounters = Encounters::default();
    let filler = PhraseFiller::default();
    let (asked, done) = (filler.asked.clone(), filler.done.clone());
    let mut engine = engine()
        .with_translator(Box::new(FixedTranslator))
        .with_gloss_filler(Box::new(filler))
        .with_vocabulary_tracker(Box::new(ExampleBook(
            Examples::default(),
            encounters.clone(),
        )));
    pick(&mut engine, "kaifa", "开发");
    // 单字不记
    pick(&mut engine, "xian", "先");
    assert_eq!(
        *encounters.lock().unwrap(),
        [Encounter {
            language: Language::English,
            text: "开发".to_owned(),
            translation: "develop".to_owned(),
            reading: None,
        }]
    );

    // 整句没有现成译词：交给云端翻，翻好了进相遇
    let sentence = Candidate {
        text: "先开发".to_owned(),
        kind: CandidateKind::Sentence,
        syllables: vec!["xian".to_owned(), "kai".to_owned(), "fa".to_owned()],
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    };
    engine.set_input("xiankaifa");
    engine.commit(&sentence);
    assert_eq!(*asked.lock().unwrap(), ["先开发"]);
    done.lock().unwrap().push(Encounter {
        language: Language::English,
        text: "先开发".to_owned(),
        translation: "develop first".to_owned(),
        reading: None,
    });
    engine.poll_glosses();
    assert_eq!(encounters.lock().unwrap()[1].translation, "develop first");

    // 私密输入中不记也不发
    engine.set_private(true);
    pick(&mut engine, "kaifa", "开发");
    engine.set_input("xiankaifa");
    engine.commit(&sentence);
    assert_eq!(encounters.lock().unwrap().len(), 2);
    assert_eq!(asked.lock().unwrap().len(), 1);
}

type Commits = Arc<Mutex<Vec<(Language, String, bool)>>>;

/// 同时记录上屏、例句与相遇，用于验证未调用 `annotate` 的候选上屏路径。
#[derive(Default)]
struct FullBook {
    commits: Commits,
    examples: Examples,
    encounters: Encounters,
}

impl VocabularyTracker for FullBook {
    fn exposures(&self, _language: Language, _word: &str) -> u32 {
        0
    }

    fn record_exposure(&mut self, _language: Language, _word: &str) {}

    fn record_commit(&mut self, language: Language, word: &str, used: bool) {
        self.commits
            .lock()
            .unwrap()
            .push((language, word.to_owned(), used));
    }

    fn record_encounter(&mut self, encounter: &Encounter) {
        self.encounters.lock().unwrap().push(encounter.clone());
    }

    fn record_example(&mut self, _language: Language, word: &str, source: &str, example: &str) {
        self.examples.lock().unwrap().push((
            word.to_owned(),
            source.to_owned(),
            example.to_owned(),
        ));
    }
}

#[test]
fn unannotated_commit_records_vocab_example_and_encounter() {
    let commits = Commits::default();
    let examples = Examples::default();
    let encounters = Encounters::default();
    let mut engine = engine()
        .with_translator(Box::new(FixedTranslator))
        .with_vocabulary_tracker(Box::new(FullBook {
            commits: commits.clone(),
            examples: examples.clone(),
            encounters: encounters.clone(),
        }));

    // 模拟各平台壳直接从 `query()` 布局取出未标注译文的候选并上屏
    engine.set_input("xian");
    let first = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "先")
        .unwrap();
    assert!(first.translation.is_none());
    engine.commit(&first);

    engine.set_input("kaifa");
    let word = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "开发")
        .unwrap();
    assert!(word.translation.is_none());
    engine.commit(&word);
    assert_eq!(engine.punctuate('.'), Some("。"));

    assert_eq!(
        *commits.lock().unwrap(),
        [(Language::English, "develop".to_owned(), false)]
    );
    assert_eq!(
        *encounters.lock().unwrap(),
        [Encounter {
            language: Language::English,
            text: "开发".to_owned(),
            translation: "develop".to_owned(),
            reading: None,
        }]
    );
    assert_eq!(
        *examples.lock().unwrap(),
        [(
            "develop".to_owned(),
            "开发".to_owned(),
            "先开发。".to_owned()
        )]
    );

    // 自定义短语与私密输入不应补查并记录
    let custom = Candidate {
        text: "开发".to_owned(),
        kind: CandidateKind::Custom(1),
        syllables: Vec::new(),
        reading: None,
        translation: None,
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    };
    engine.set_input("kf");
    engine.commit(&custom);
    engine.set_private(true);
    engine.set_input("kaifa");
    engine.commit(&word);
    assert_eq!(commits.lock().unwrap().len(), 1);
    assert_eq!(encounters.lock().unwrap().len(), 1);
}

#[test]
fn unannotated_traditional_commit_looks_up_the_simplified_word() {
    let commits = Commits::default();
    let examples = Examples::default();
    let encounters = Encounters::default();
    let mut engine = engine()
        .with_translator(Box::new(FixedTranslator))
        .with_vocabulary_tracker(Box::new(FullBook {
            commits: commits.clone(),
            examples: examples.clone(),
            encounters: encounters.clone(),
        }));
    engine.set_traditional(crate::TraditionalVariant::Taiwan);

    // 繁体输出开着：壳从 `query()` 拿到的是没标译文的繁体候选，释义表里只有简体「开发」
    engine.set_input("kaifa");
    let word = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "開發")
        .unwrap();
    assert!(word.translation.is_none());
    // 交给应用的仍是繁体，补查与记录按简体
    assert_eq!(engine.commit(&word), "開發");
    assert_eq!(engine.punctuate('.'), Some("。"));

    assert_eq!(
        *commits.lock().unwrap(),
        [(Language::English, "develop".to_owned(), false)]
    );
    assert_eq!(
        *encounters.lock().unwrap(),
        [Encounter {
            language: Language::English,
            text: "开发".to_owned(),
            translation: "develop".to_owned(),
            reading: None,
        }]
    );
    assert_eq!(
        *examples.lock().unwrap(),
        [("develop".to_owned(), "开发".to_owned(), "开发。".to_owned())]
    );
}

#[test]
fn disabling_vocabulary_stops_all_writes_and_fresh_marks_while_keeping_glosses() {
    type Exposures = Arc<Mutex<HashMap<(Language, String), u32>>>;

    let book: Exposures = Arc::default();
    let commits = Commits::default();
    let examples = Examples::default();
    let encounters = Encounters::default();
    let asked_translations: Arc<Mutex<Vec<String>>> = Arc::default();
    let pending_translations: Arc<Mutex<Vec<Encounter>>> = Arc::default();

    struct CountingBook {
        exposures: Exposures,
        commits: Commits,
        examples: Examples,
        encounters: Encounters,
    }

    impl VocabularyTracker for CountingBook {
        fn exposures(&self, language: Language, word: &str) -> u32 {
            self.exposures
                .lock()
                .unwrap()
                .get(&(language, word.to_owned()))
                .copied()
                .unwrap_or(0)
        }

        fn record_exposure(&mut self, language: Language, word: &str) {
            *self
                .exposures
                .lock()
                .unwrap()
                .entry((language, word.to_owned()))
                .or_default() += 1;
        }

        fn record_commit(&mut self, language: Language, word: &str, used: bool) {
            self.commits
                .lock()
                .unwrap()
                .push((language, word.to_owned(), used));
        }

        fn record_encounter(&mut self, encounter: &Encounter) {
            self.encounters.lock().unwrap().push(encounter.clone());
        }

        fn record_example(&mut self, _language: Language, word: &str, source: &str, example: &str) {
            self.examples.lock().unwrap().push((
                word.to_owned(),
                source.to_owned(),
                example.to_owned(),
            ));
        }
    }

    struct RecordingPhraseFiller {
        asked: Arc<Mutex<Vec<String>>>,
        ready: Arc<Mutex<Vec<Encounter>>>,
    }

    impl GlossFiller for RecordingPhraseFiller {
        fn request(&mut self, _language: Language, _word: &str) {}

        fn poll(&mut self) -> Vec<FilledGloss> {
            Vec::new()
        }

        fn translate(&mut self, _language: Language, text: &str) {
            self.asked.lock().unwrap().push(text.to_owned());
        }

        fn poll_translations(&mut self) -> Vec<Encounter> {
            std::mem::take(&mut *self.ready.lock().unwrap())
        }
    }

    let mut engine = engine()
        .with_translator(Box::new(FixedTranslator))
        .with_vocabulary_tracker(Box::new(CountingBook {
            exposures: book.clone(),
            commits: commits.clone(),
            examples: examples.clone(),
            encounters: encounters.clone(),
        }))
        .with_gloss_filler(Box::new(RecordingPhraseFiller {
            asked: asked_translations.clone(),
            ready: pending_translations.clone(),
        }));

    // 先攒半句话，随后关闭生词本：半句话应被立刻丢弃，不能在之后泄漏成例句
    pick(&mut engine, "kaifa", "开发");
    engine.set_vocabulary_enabled(false);
    assert!(!engine.vocabulary_enabled());
    assert_eq!(engine.punctuate('.'), Some("。"));
    assert!(examples.lock().unwrap().is_empty());

    // 关掉期间的在飞整句翻译回来也应丢弃
    pending_translations.lock().unwrap().push(Encounter {
        language: Language::English,
        text: "秘密聊天".to_owned(),
        translation: "secret chat".to_owned(),
        reading: None,
    });
    engine.poll_glosses();
    assert_eq!(
        encounters.lock().unwrap().len(),
        1,
        "只应有开启前那一次相遇"
    );

    // 关闭生词本后：候选旁仍照常显示译词，但不再标生词；上屏、直接上屏译词、整句都不写生词本
    let commits_before = commits.lock().unwrap().len();
    engine.set_input("kaifa");
    let mut query = engine.query().unwrap();
    engine.annotate(&mut query.candidates);
    let dev = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .unwrap()
        .clone();
    let tr = dev.translation.as_ref().expect("候选译词仍应显示");
    assert_eq!(tr.senses()[0].text, "develop");
    assert!(!tr.senses()[0].fresh, "关闭生词本后不再标生词");

    engine.note_displayed(query.candidates.items.iter());
    assert_eq!(engine.commit(&dev), "开发");
    assert_eq!(engine.punctuate('.'), Some("。"));
    engine.set_input("kaifa");
    let mut query = engine.query().unwrap();
    engine.annotate(&mut query.candidates);
    let dev = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .unwrap()
        .clone();
    assert_eq!(
        engine.commit_translation(&dev, 0).as_deref(),
        Some("develop")
    );

    // 整句也不触发生词本整句翻译
    engine.set_input("xiankaifa");
    let sentence = engine.query().unwrap().candidates.items[0].clone();
    engine.commit(&sentence);
    engine.break_chain();

    assert!(book.lock().unwrap().is_empty());
    assert_eq!(commits.lock().unwrap().len(), commits_before);
    assert!(examples.lock().unwrap().is_empty());
    assert_eq!(encounters.lock().unwrap().len(), 1);
    assert!(asked_translations.lock().unwrap().is_empty());

    // 重新开启生词本后恢复标生词与记录
    engine.set_vocabulary_enabled(true);
    engine.set_input("kaifa");
    let mut query = engine.query().unwrap();
    engine.annotate(&mut query.candidates);
    let dev = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .unwrap()
        .clone();
    assert!(dev.translation.as_ref().unwrap().senses()[0].fresh);
    engine.note_displayed(query.candidates.items.iter());
    engine.commit(&dev);
    assert_eq!(engine.punctuate('.'), Some("。"));
    assert_eq!(
        book.lock()
            .unwrap()
            .get(&(Language::English, "develop".into())),
        Some(&1)
    );
    assert_eq!(commits.lock().unwrap().len(), commits_before + 1);
    assert_eq!(examples.lock().unwrap().len(), 1);
    assert_eq!(encounters.lock().unwrap().len(), 2);
}
