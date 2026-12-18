//! 个人学习、退格撤销、个人 bigram 造词与附加词库测试。

use super::*;

mod gloss;
mod input_log;
mod sentence_choice;

#[test]
fn erasing_the_last_commit_and_choosing_another_word_retracts_its_learning() {
    let mut engine = engine().with_learner(Box::new(CountingLearner(HashMap::new())));
    let pick = |engine: &mut Engine, input: &str, text: &str| {
        engine.set_input(input);
        let candidate = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == text && c.kind == CandidateKind::Chinese)
            .unwrap();
        engine.commit(&candidate);
    };
    // 选了 开放，退两格整个删掉，重打 kaifa 选 开发：开放 的那次不算
    pick(&mut engine, "kaifa", "开放");
    assert_eq!(engine.learner().weight("开放"), 1);
    engine.note_backspace();
    engine.note_backspace();
    pick(&mut engine, "kaifa", "开发");
    assert_eq!(engine.learner().weight("开放"), 0);
    assert_eq!(engine.learner().choice_weight("kaifa", "开放"), 0);
    assert_eq!(engine.learner().weight("开发"), 1);
    // 只退了一格不算删掉
    pick(&mut engine, "kaifa", "开放");
    engine.note_backspace();
    pick(&mut engine, "kaifa", "开发");
    assert_eq!(engine.learner().weight("开放"), 1);
    // 整个删掉之后打的是别的拼音：不撤销
    engine.note_backspace();
    engine.note_backspace();
    pick(&mut engine, "xian", "先");
    assert_eq!(engine.learner().weight("开发"), 2);
    // 删得比记着的几次上屏加起来（开放 先 开放 开发，7 个字）还多：在改别处，不撤销
    pick(&mut engine, "kaifa", "开放");
    for _ in 0..8 {
        engine.note_backspace();
    }
    pick(&mut engine, "kaifa", "开发");
    assert_eq!(engine.learner().weight("开放"), 2);
}

#[test]
fn erasing_several_commits_and_retyping_retracts_the_wrong_one() {
    let mut engine = engine().with_learner(Box::new(CountingLearner(HashMap::new())));
    let pick = |engine: &mut Engine, input: &str, text: &str| {
        engine.set_input(input);
        let candidate = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == text && c.kind == CandidateKind::Chinese)
            .unwrap();
        engine.commit(&candidate);
    };
    // 打了 开放先 才发现 开放 错了：三格删光两个词，重打 kaifa 选 开发、再打 xian 选 先
    pick(&mut engine, "kaifa", "开放");
    pick(&mut engine, "xian", "先");
    for _ in 0..3 {
        engine.note_backspace();
    }
    pick(&mut engine, "kaifa", "开发");
    assert_eq!(engine.learner().weight("开放"), 0);
    assert_eq!(engine.learner().choice_weight("kaifa", "开放"), 0);
    // 先 重打后还是 先：不算选错，计数照旧
    pick(&mut engine, "xian", "先");
    assert_eq!(engine.learner().weight("先"), 2);
    // 中间隔着标点与原样上屏的英文也一样：开放，gist先 全删掉重打
    pick(&mut engine, "kaifa", "开放");
    assert_eq!(engine.punctuate(','), Some("，"));
    engine.set_input("gist");
    engine.take_raw();
    pick(&mut engine, "xian", "先");
    for _ in 0..8 {
        engine.note_backspace();
    }
    pick(&mut engine, "kaifa", "开发");
    assert_eq!(engine.learner().weight("开放"), 0);
    assert_eq!(engine.learner().weight("开发"), 2);
}

#[test]
fn splitting_a_buffer_into_a_word_and_a_sentence_forms_the_whole_phrase() {
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    let mut engine = engine().with_learner(Box::new(learner));
    let mut phrase = String::new();
    // 每次都是先自选 想，剩下的 kaifaxian 用整句候选上屏
    for round in 1..=2 {
        engine.set_input("xiangkaifaxian");
        let xiang = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "想" && c.kind == CandidateKind::Chinese)
            .unwrap();
        engine.commit(&xiang);
        assert_eq!(engine.composition().text(), "kaifaxian");
        let rest = engine.query().unwrap().candidates.items[0].clone();
        assert_eq!(rest.kind, CandidateKind::Sentence, "round {round}");
        let head = rest.text.strip_suffix('先').unwrap().to_owned();
        engine.commit(&rest);
        assert!(engine.composition().is_empty());
        phrase = format!("想{}", rest.text);
        // 接缝处（想 → 开X）按自选记双份，整句内部的接续记一份；整段拼音 → 合成词 记一次选择
        let learned = shared.lock().unwrap();
        assert_eq!(
            learned.1.pair(Some("想"), &head),
            round * EXPLICIT_TRANSITION_WEIGHT
        );
        assert_eq!(learned.1.pair(Some(&head), "先"), round);
        drop(learned);
        assert_eq!(
            engine.learner().choice_weight("xiangkaifaxian", &phrase),
            round
        );
        // 第一次就整段合成 想开X先；接缝处不造两字词
        let words = shared.lock().unwrap().0.clone();
        assert_eq!(words, [phrase.clone()], "round {round}");
        engine.note_passthrough('\n');
    }
    // 第三次整段打出来：合成词直接排第一
    engine.set_input("xiangkaifaxian");
    assert_eq!(texts_of(&engine)[0], phrase);
}

#[test]
fn commit_feeds_learner_and_reorders() {
    let mut engine = engine().with_learner(Box::new(CountingLearner(HashMap::new())));
    engine.set_input("kaif");
    let query = engine.query().unwrap();
    let kaifa = query
        .candidates
        .items
        .iter()
        .find(|c| c.text == "开发")
        .unwrap()
        .clone();
    assert_eq!(engine.commit(&kaifa), "开发");
    assert!(engine.composition().is_empty());

    // 同一输入串再打：选过的 开发 压过词频更高的 开放
    engine.set_input("kaif");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "开发");
    // 换个输入串（`kai'fa`，分隔符不计）也算同一串；`kaifang` 不算
    engine.set_input("kai'f");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "开发");
    engine.set_input("kaifazhe");
    let items = engine.query().unwrap().candidates.items;
    let kaifa = items.iter().find(|c| c.text == "开发").unwrap().clone();
    // 从长输入里选前缀词：按消耗掉的那段（`kaifa`）记
    engine.commit(&kaifa);
    engine.set_input("kaifa");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "开发");
}

#[test]
fn word_ranking_follows_the_previous_committed_word() {
    let dictionary =
        Dictionary::parse("把\tba\t3000000\n吧\tba\t2000000\n做了\tzuo le\t5000\n").unwrap();
    let mut engine = Engine::new(dictionary).with_language_model(Box::new(BaModel));
    let first = |engine: &mut Engine| engine.query().unwrap().candidates.items[0].text.clone();
    // 句首：模型说 把
    engine.set_input("ba");
    assert_eq!(first(&mut engine), "把");
    // 做了 上屏之后再打 ba：吧
    engine.set_input("zuole");
    let done = engine.query().unwrap().candidates.items[0].clone();
    engine.commit(&done);
    engine.set_input("ba");
    assert_eq!(first(&mut engine), "吧");
    // 标点断句后回到句首
    engine.punctuate('。');
    engine.set_input("ba");
    assert_eq!(first(&mut engine), "把");
}

#[test]
fn erasing_a_committed_sentence_retracts_its_transitions() {
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    let mut engine = engine().with_learner(Box::new(learner));
    engine.set_input("xiangkaifa");
    let sentence = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(sentence.kind, CandidateKind::Sentence);
    engine.commit(&sentence);
    assert_eq!(shared.lock().unwrap().1.pair(Some("想"), "开发"), 1);
    // 想开发 三个字全删掉，重打前缀 xiang 选 想：整句路径的两条转移退回，想 按点选记双份
    for _ in 0..3 {
        engine.note_backspace();
    }
    engine.set_input("xiangkaifa");
    let xiang = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "想" && c.kind == CandidateKind::Chinese)
        .unwrap();
    engine.commit(&xiang);
    let ngram = &shared.lock().unwrap().1;
    assert_eq!(ngram.pair(Some("想"), "开发"), 0);
    assert_eq!(ngram.pair(None, "想"), EXPLICIT_TRANSITION_WEIGHT);
}

/// 撤回一次选择之后，上文与记下的转移都要接在撤掉那个词的前面，不能挂在它身上。
///
/// `jiaoyizhongxin` 选「交易」、再选单字「中」、退格撤回、接着选「中心」：
/// 记下的是「交易 → 中心」，没有「中 → 中心」，排「中心」时的上文也是「交易」。
#[test]
fn undoing_a_pick_attaches_the_next_word_to_the_word_before_it() {
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    let dictionary = "交易\tjiao yi\t5000\n中心\tzhong xin\t5000\n中\tzhong\t900\n";
    let mut engine =
        Engine::new(Dictionary::parse(dictionary).unwrap()).with_learner(Box::new(learner));

    let select = |engine: &mut Engine, text: &str| {
        let candidate = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == text && c.kind == CandidateKind::Chinese)
            .unwrap();
        engine.commit(&candidate);
    };

    engine.set_input("jiaoyizhongxin");
    select(&mut engine, "交易");
    select(&mut engine, "中");
    assert_eq!(engine.composition().text(), "xin");

    assert!(engine.undo_selection(), "刚选过，撤得回来");
    assert_eq!(engine.chain.previous(), Some("交易"), "上文该退回交易");

    select(&mut engine, "中心");
    assert!(engine.composition().is_empty());

    let ngram = &shared.lock().unwrap().1;
    assert_eq!(
        ngram.pair(Some("中"), "中心"),
        0,
        "撤掉的那个字不该留下转移"
    );
    assert!(
        ngram.pair(Some("交易"), "中心") > 0,
        "该记成 交易 → 中心，实际 {:?}",
        ngram.pair(Some("交易"), "中心")
    );
}

#[test]
fn commits_feed_the_personal_bigram_and_form_words() {
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    let mut engine = engine().with_learner(Box::new(learner));

    // 整句上屏：按路径上的词记转移，第一个词在句首；带单字的整句（想 + 开发）不记成用户词
    engine.set_input("xiangkaifa");
    let sentence = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(sentence.kind, CandidateKind::Sentence);
    engine.commit(&sentence);
    {
        let ngram = &shared.lock().unwrap().1;
        assert_eq!(ngram.pair(None, "想"), 1);
        assert_eq!(ngram.pair(Some("想"), "开发"), 1);
    }

    // 标点断句；之后连续从同一段拼音里选 开发 + 先：第一次就自动造词 开发先
    engine.punctuate('，');
    let select = |engine: &mut Engine, text: &str| {
        let candidate = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == text && c.kind == CandidateKind::Chinese)
            .unwrap();
        engine.commit(&candidate);
    };
    for round in 1..=2 {
        engine.set_input("kaifaxian");
        select(&mut engine, "开发");
        assert_eq!(engine.composition().text(), "xian");
        select(&mut engine, "先");
        assert!(engine.composition().is_empty());
        // 用户自己点选的词，转移按 EXPLICIT_TRANSITION_WEIGHT 份记
        let learned = shared.lock().unwrap();
        assert_eq!(
            learned.1.pair(None, "开发"),
            round * EXPLICIT_TRANSITION_WEIGHT
        );
        assert_eq!(
            learned.1.pair(Some("开发"), "先"),
            round * EXPLICIT_TRANSITION_WEIGHT
        );
        assert_eq!(learned.0.len(), 1, "round {round}");
        engine.note_passthrough('\n');
    }
    assert_eq!(shared.lock().unwrap().0, ["开发先"]);

    // 分两段打的要三次：咖啡 + 开 记两次不造词，第三次造
    for round in 1..=3 {
        engine.set_input("kafei");
        select(&mut engine, "咖啡");
        engine.set_input("kai");
        select(&mut engine, "开");
        assert_eq!(
            shared.lock().unwrap().1.pair(Some("咖啡"), "开"),
            round * EXPLICIT_TRANSITION_WEIGHT
        );
        assert_eq!(shared.lock().unwrap().0.len(), 1 + usize::from(round == 3));
        engine.punctuate('。');
    }
    assert_eq!(shared.lock().unwrap().0, ["开发先", "咖啡开"]);
}

#[test]
fn extra_dictionaries_join_lookup_and_sentences() {
    let mut engine = Engine::new(Dictionary::parse(SAMPLE).unwrap());
    engine.set_input("zhangtao");
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|c| c.text != "账套")
    );
    let extra = Dictionary::parse("账套\tzhang tao\t500\n").unwrap();
    engine.set_extra_dictionaries(vec![extra]);
    engine.set_input("zhangtao");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "账套");
    // 整句词图也能用上附加词库里的词
    engine.set_input("kaifazhangtao");
    let sentence = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.kind == CandidateKind::Sentence)
        .unwrap();
    assert_eq!(sentence.text, "开发账套");
    engine.set_extra_dictionaries(Vec::new());
    engine.set_input("zhangtao");
    assert!(
        engine
            .query()
            .unwrap()
            .candidates
            .items
            .iter()
            .all(|c| c.text != "账套")
    );
}

#[test]
fn chosen_three_char_dictionary_word_beats_sentence_even_without_user_word() {
    // 词库三字词 左上角 不在语言模型里、分低于拆字整句 做上叫：选过一次 左上角 后，原键与纠错键下都留在整句前面
    struct SingleCharModel;
    impl sentence::LanguageModel for SingleCharModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            matches!(word, "做" | "上" | "叫").then_some(-2.0)
        }
    }
    let dictionary =
        "左上角\tzuo shang jiao\t155\n做\tzuo\t90000\n上\tshang\t90000\n叫\tjiao\t90000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(SingleCharModel))
        .with_learner(Box::new(CountingLearner(HashMap::new())));

    engine.set_input("zuoshangjiao");
    let before = texts_of(&engine);
    assert_eq!(before[0], "做上叫");
    assert_eq!(before[1], "左上角");

    let word = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "左上角" && c.kind == CandidateKind::Chinese)
        .unwrap();
    engine.commit(&word);

    engine.set_input("zuoshangjiao");
    let after = texts_of(&engine);
    assert_eq!(after[0], "左上角");
    assert_eq!(after[1], "做上叫");

    // 敲错一个字母纠回 zuo'shang'jiao 时，同样命中已选词保护
    engine.set_input("zoshangjiao");
    let corrected = texts_of(&engine);
    assert_eq!(corrected[0], "左上角");
}

#[test]
fn erasing_wrong_sentence_and_retyping_with_corrected_typo_retracts_its_transitions() {
    struct SingleCharModel;
    impl sentence::LanguageModel for SingleCharModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            matches!(word, "做" | "上" | "叫").then_some(-2.0)
        }
    }
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    let dictionary =
        "左上角\tzuo shang jiao\t155\n做\tzuo\t90000\n上\tshang\t90000\n叫\tjiao\t90000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(SingleCharModel))
        .with_learner(Box::new(learner));

    // 先误上屏整句 做上叫，把 做→上→叫 记进个人 n-gram
    engine.set_input("zuoshangjiao");
    let wrong = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(wrong.text, "做上叫");
    assert_eq!(wrong.kind, CandidateKind::Sentence);
    engine.commit(&wrong);
    assert_eq!(shared.lock().unwrap().1.pair(Some("做"), "上"), 1);
    assert_eq!(shared.lock().unwrap().1.pair(Some("上"), "叫"), 1);

    // 退三格删光，重打时手误少打一个字母（zuoshangjao 纠错为 zuo'shang'jiao）并选 左上角：应同步撤销 做上叫 的转移
    for _ in 0..3 {
        engine.note_backspace();
    }
    engine.set_input("zuoshangjao");
    let right = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "左上角" && c.kind == CandidateKind::Chinese)
        .unwrap();
    engine.commit(&right);
    assert_eq!(shared.lock().unwrap().1.pair(Some("做"), "上"), 0);
    assert_eq!(shared.lock().unwrap().1.pair(Some("上"), "叫"), 0);
}

#[test]
fn chosen_two_char_dictionary_word_beats_sentence_after_two_selections() {
    struct SingleCharModel;
    impl sentence::LanguageModel for SingleCharModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            matches!(word, "一" | "接").then_some(-0.5)
        }
    }
    let dictionary = "已接\tyi jie\t10\n一\tyi\t90000\n接\tjie\t90000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(SingleCharModel))
        .with_learner(Box::new(WordLearner::default()));

    // 未选过时：模型不认识 已接，单字整句 一接 排第一
    engine.set_input("yijie");
    let before = texts_of(&engine);
    assert_eq!(before[0], "一接");
    assert_eq!(before[1], "已接");

    // 选第 1 次后：Viterbi 仍偏 一接，本地整句插入不因单次选择就锁死两字词库词
    let pick_word = |engine: &mut Engine| {
        engine.set_input("yijie");
        let word = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "已接" && c.kind == CandidateKind::Chinese)
            .unwrap();
        engine.commit(&word);
    };
    pick_word(&mut engine);
    engine.set_input("yijie");
    assert_eq!(texts_of(&engine)[0], "一接");

    // 选满 2 次后：已接 排在 一接 整句之前
    pick_word(&mut engine);
    engine.set_input("yijie");
    let after = texts_of(&engine);
    assert_eq!(after[0], "已接");
    assert_eq!(after[1], "一接");
}

#[test]
fn picking_generated_sentence_learns_ngram_and_promotes_it_next_time() {
    struct MockModel;
    impl sentence::LanguageModel for MockModel {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "为") => Some(-1.0),
                (None, "维") => Some(-1.5),
                (None, "位") => Some(-2.0),
                (None, "未") => Some(-4.0),
                (Some("为"), "侵权") => Some(-1.0),
                (Some("维"), "侵权") => Some(-1.5),
                (Some("位"), "侵权") => Some(-2.0),
                (Some("未"), "侵权") => Some(-4.0),
                (None, "侵权") => Some(-3.0),
                _ => None,
            }
        }
    }
    struct MockGenerator;
    impl sentence::SentenceScorer for MockGenerator {
        fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
            vec![-1.0; texts.len()]
        }
        fn generate(&self, _keys: &str, _beam: usize, _max_chars: usize) -> Vec<String> {
            vec!["未侵权".to_owned()]
        }
        fn generates(&self) -> bool {
            true
        }
    }
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    // 给词图前 3 留足高分同音字，确保 `未侵权` 只由生成器以 `Generated` 形态产出
    let dictionary =
        "为\twei\t90000\n维\twei\t85000\n位\twei\t80000\n未\twei\t20000\n侵权\tqin quan\t50000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(MockModel))
        .with_sentence_scorer(Box::new(MockGenerator), None, None, None)
        .with_learner(Box::new(learner));

    // 未选过时：3 音节词图整句 为侵权 排第一，通变生成 未侵权 排第二
    engine.set_input("weiqinquan");
    let before = engine.query().unwrap().candidates.items;
    assert_eq!(before[0].text, "为侵权");
    assert_eq!(before[0].kind, CandidateKind::Sentence);
    assert_eq!(before[1].text, "未侵权");
    assert_eq!(before[1].kind, CandidateKind::Generated);

    // 显式选第二条生成整句 未侵权：同时学会 未→侵权 转移（显式权重）与 weiqinquan→未侵权 选择记忆
    engine.commit(&before[1]);
    assert!(shared.lock().unwrap().1.pair(Some("未"), "侵权") >= 2);

    // 下次输入 weiqinquan，未侵权 直接排第一
    engine.set_input("weiqinquan");
    let after = texts_of(&engine);
    assert_eq!(after[0], "未侵权");
}

#[test]
fn picking_alternate_sentence_learns_transitions_and_promotes_it() {
    struct AltModel;
    impl sentence::LanguageModel for AltModel {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "为") => Some(-1.0),
                (Some("为"), "侵权") => Some(-1.0),
                (Some("侵权"), "吗") => Some(-1.0),
                (Some("侵权"), "嘛") => Some(-2.5),
                _ => None,
            }
        }
    }
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    let dictionary = "为\twei\t90000\n侵权\tqin quan\t50000\n吗\tma\t90000\n嘛\tma\t20000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(AltModel))
        .with_learner(Box::new(learner));

    // 4 音节出备选整句：1. 为侵权吗  2. 为侵权嘛
    engine.set_input("weiqinquanma");
    let before = engine.query().unwrap().candidates.items;
    assert_eq!(before[0].text, "为侵权吗");
    assert_eq!(before[0].kind, CandidateKind::Sentence);
    let alt = before
        .iter()
        .find(|c| c.text == "为侵权嘛" && c.kind == CandidateKind::Sentence)
        .cloned()
        .expect("应给出第 2 条备选整句 为侵权嘛");

    // 选备选整句 为侵权嘛：词序列应成功对齐并记入个人 n-gram 与选择记忆
    engine.commit(&alt);
    assert!(shared.lock().unwrap().1.pair(Some("侵权"), "嘛") >= 2);

    // 下次输入 weiqinquanma，为侵权嘛 直接排第一
    engine.set_input("weiqinquanma");
    assert_eq!(texts_of(&engine)[0], "为侵权嘛");
}

#[test]
fn erasing_wrong_sentence_and_picking_generated_sentence_retracts_choice() {
    struct MockModel;
    impl sentence::LanguageModel for MockModel {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "为") => Some(-1.0),
                (None, "维") => Some(-1.5),
                (None, "位") => Some(-2.0),
                (None, "未") => Some(-4.0),
                (Some("为"), "侵权") => Some(-1.0),
                (Some("维"), "侵权") => Some(-1.5),
                (Some("位"), "侵权") => Some(-2.0),
                (Some("未"), "侵权") => Some(-4.0),
                (None, "侵权") => Some(-3.0),
                _ => None,
            }
        }
    }
    struct MockGenerator;
    impl sentence::SentenceScorer for MockGenerator {
        fn score(&self, _context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
            vec![-1.0; texts.len()]
        }
        fn generate(&self, _keys: &str, _beam: usize, _max_chars: usize) -> Vec<String> {
            vec!["未侵权".to_owned()]
        }
        fn generates(&self) -> bool {
            true
        }
    }
    let shared = Arc::new(Mutex::new((Vec::new(), sentence::UserNgram::default())));
    let learner = WordLearner {
        shared: Arc::clone(&shared),
        ..WordLearner::default()
    };
    // 给词图前 3 留足高分同音字，确保 `未侵权` 只由生成器以 `Generated` 形态产出
    let dictionary =
        "为\twei\t90000\n维\twei\t85000\n位\twei\t80000\n未\twei\t20000\n侵权\tqin quan\t50000\n";
    let mut engine = Engine::new(Dictionary::parse(dictionary).unwrap())
        .with_language_model(Box::new(MockModel))
        .with_sentence_scorer(Box::new(MockGenerator), None, None, None)
        .with_learner(Box::new(learner));

    // 先误按空格上屏第 1 条整句 为侵权
    engine.set_input("weiqinquan");
    let wrong = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(wrong.text, "为侵权");
    engine.commit(&wrong);
    assert_eq!(shared.lock().unwrap().1.pair(Some("为"), "侵权"), 1);

    // 退三格删光，重打并选第 2 条生成整句 未侵权：为侵权 的选择与转移应被撤回，未侵权 直接排第一
    for _ in 0..3 {
        engine.note_backspace();
    }
    engine.set_input("weiqinquan");
    let right = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "未侵权")
        .unwrap();
    engine.commit(&right);
    assert_eq!(shared.lock().unwrap().1.pair(Some("为"), "侵权"), 0);

    engine.set_input("weiqinquan");
    assert_eq!(texts_of(&engine)[0], "未侵权");
}
