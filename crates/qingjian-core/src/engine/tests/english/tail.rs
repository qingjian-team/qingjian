//! 句末英文词并入整句（`kaifarust` → 开发rust）：与拼音读法比分、个人数据不左右比分、原样上屏不学成英文词。

use crate::engine::tests::{SAMPLE, WordLearner, engine, texts_of};
use crate::sentence::LanguageModel;
use crate::{Candidate, CandidateKind, Engine, Learner};
use qingjian_dictionary::{Dictionary, WordList};

/// 句末的英文词：`kaifarust` → 开发rust 排第一，拼音行是 `kai'fa'rust`，上屏吃掉整段并把 rust 记进个人英文词表。
#[test]
fn english_word_at_the_end_of_pinyin_joins_the_sentence() {
    let words =
        WordList::parse("rust\trust\t3740\nID\tid\t4610\nto\tto\t7430\nfan\tfan\t4500\n").unwrap();
    let mut engine = engine().with_english(words);

    engine.set_input("kaifarust");
    let query = engine.query().unwrap();
    let first = query.candidates.items[0].clone();
    assert_eq!(first.text, "开发rust");
    assert_eq!(first.kind, CandidateKind::Sentence);
    assert_eq!(first.syllables, ["kai", "fa", "rust"]);
    assert_eq!(query.tail, "rust");
    assert_eq!(query.marked_text(), "kai'fa'rust");
    // 头段的词照常出（逐词上屏也行）
    assert!(query.candidates.items.iter().any(|c| c.text == "开发"));
    assert_eq!(engine.commit(&first), "开发rust");
    assert!(engine.composition().is_empty());

    // 两个字母的尾段只认缩写词：ID 行，to 不行（`kaifato` 按拼音读）
    engine.set_input("kaifaid");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "开发ID");
    engine.set_input("kaifato");
    let all: Vec<String> = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .map(|c| c.text)
        .collect();
    assert!(!all.iter().any(|t| t.ends_with("to")), "{all:?}");

    // 尾段本身是合法拼音又不到四个字母（`fan`）：就是拼音，开饭 照旧
    engine.set_input("kaifan");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "开饭");
}

/// 尾段也是合法拼音时两种读法比分：`wodedatabase` 英文赢（拼音读法是四个散字），拼音读法排第二；
/// `womenqubeijing` 拼音赢（北京 是常用词），输了的英文读法不出。
#[test]
fn pinyin_like_english_tail_competes_with_the_plain_reading() {
    const DICT: &str = "我\two\t900000\n的\tde\t800000\n我的\two de\t500000\n大\tda\t50000\n塔\tta\t3000\n巴\tba\t3000\n瑟\tse\t500\n\
        我们\two men\t400000\n去\tqu\t300000\n北京\tbei jing\t200000\n北\tbei\t20000\n京\tjing\t10000\n";
    let words = WordList::parse("database\tdatabase\t4310\nBeijing\tbeijing\t4500\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap()).with_english(words);

    engine.set_input("wodedatabase");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "我的database");
    // 拼音读法第二（末尾 se 被敲错边读成 的，散字路径本来就随便）
    assert!(query.candidates.items[1].text.starts_with("我的大塔巴"));
    assert_eq!(query.candidates.items[1].kind, CandidateKind::Sentence);
    assert_eq!(query.marked_text(), "wo'de'database");

    engine.set_input("womenqubeijing");
    let query = engine.query().unwrap();
    assert_eq!(query.candidates.items[0].text, "我们去北京");
    assert!(
        !query
            .candidates
            .items
            .iter()
            .any(|c| c.text.ends_with("Beijing"))
    );
    assert_eq!(query.marked_text(), "wo'men'qu'bei'jing");

    // 上屏英文赢了的整句：吃掉整段，英文词是最后一个词
    engine.set_input("wodedatabase");
    let mixed = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(mixed.syllables, ["wo", "de", "database"]);
    assert_eq!(engine.commit(&mixed), "我的database");
    assert!(engine.composition().is_empty());
}

/// 个人 n-gram 再肥也不该左右「混输还是纯拼音」：头段只覆盖一部分音节，整段读法多出来的那几个音节
/// 会白拿一份按长度累积的个人加成，用户打得越多混输越打不出来。比分只看静态模型加敲错代价。
#[test]
fn personal_ngram_does_not_decide_between_mixed_and_plain_readings() {
    const DICT: &str = "我\two\t900000\n的\tde\t800000\n我的\two de\t500000\n大\tda\t50000\n塔\tta\t3000\n巴\tba\t3000\n瑟\tse\t500\n";

    struct NgramLearner(crate::sentence::UserNgram);

    impl Learner for NgramLearner {
        fn record(&mut self, _candidate: &Candidate) {}

        fn weight(&self, _text: &str) -> u32 {
            0
        }

        fn user_ngram(&self) -> Option<&crate::sentence::UserNgram> {
            Some(&self.0)
        }
    }

    let mut ngram = crate::sentence::UserNgram::default();
    // 把纯拼音那条读法的每一步都记成用户的老习惯
    for (previous, word) in [
        (None, "我的"),
        (Some("我的"), "大"),
        (Some("大"), "塔"),
        (Some("塔"), "巴"),
        (Some("巴"), "瑟"),
    ] {
        ngram.record_times(
            crate::sentence::Context {
                previous,
                earlier: None,
            },
            word,
            5000,
        );
    }

    let words = WordList::parse("database\tdatabase\t4310\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_english(words)
        .with_learner(Box::new(NgramLearner(ngram)));

    engine.set_input("wodedatabase");
    let first = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(first.text, "我的database", "个人 n-gram 不该把混输压下去");
}

/// 英文词频只问随包表：个人英文表存的是使用次数，当 Zipf×1000 读会一律塌到兜底值
/// （`English` 用过两次 → Zipf 0.002 → 兜底 3.0，真实 5.19），等于用过一次反而更难打出来。
#[test]
fn personal_english_usage_count_does_not_replace_the_shipped_frequency() {
    const DICT: &str = "我\two\t900000\n的\tde\t800000\n我的\two de\t500000\n大\tda\t50000\n塔\tta\t3000\n巴\tba\t3000\n瑟\tse\t500\n";

    struct PersonalEnglish(WordList);

    impl Learner for PersonalEnglish {
        fn record(&mut self, _candidate: &Candidate) {}

        fn weight(&self, _text: &str) -> u32 {
            0
        }

        fn user_english(&self) -> Option<&WordList> {
            Some(&self.0)
        }
    }

    // 个人表里是「用过 1 次」，随包表里是 Zipf 5.19。个人表排在前面，按 Zipf×1000 读就是 0.001，
    // 会被夹到兜底的 Zipf 3，白丢 5 nat
    let personal = WordList::parse("database\tdatabase\t1\n").unwrap();
    let shipped = WordList::parse("database\tdatabase\t5190\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_english(shipped)
        .with_learner(Box::new(PersonalEnglish(personal)));

    let tail = engine
        .split_english_tail("wodedatabase")
        .expect("末尾是英文词");
    let expected = (5.19 - 9.0) * std::f64::consts::LN_10;
    assert!(
        (tail.log_prob - expected).abs() < 1e-9,
        "log_prob {} 不是随包表的 Zipf 5.19（{expected}）",
        tail.log_prob,
    );

    engine.set_input("wodedatabase");
    let first = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(first.text, "我的database");
}

#[derive(Default)]
struct EnglishLearner {
    words: Vec<String>,
    list: Option<WordList>,
}

impl Learner for EnglishLearner {
    fn record(&mut self, _candidate: &Candidate) {}

    fn weight(&self, _text: &str) -> u32 {
        0
    }

    fn learn_english(&mut self, word: &str) {
        self.words.push(word.to_owned());
        let tsv: String = self
            .words
            .iter()
            .map(|w| format!("{w}\t{w}\t1\n"))
            .collect();
        self.list = WordList::parse(&tsv).ok();
    }

    fn user_english(&self) -> Option<&WordList> {
        self.list.as_ref()
    }
}

/// 打不出来时原样上屏的整串（`kaifarust`）不学成英文词，学进去了也不许堵掉混输：
/// 它能读成「拼音头 + 英文尾」，把整串当英文词会让 `split_english_tail` 一开头就退出，
/// 于是越打不出来学得越多、越学越打不出来。
#[test]
fn a_raw_committed_mixed_input_does_not_block_the_english_tail() {
    let words = WordList::parse("rust\trust\t3740\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(SAMPLE).unwrap())
        .with_english(words)
        .with_learner(Box::new(EnglishLearner::default()));

    // 原样上屏整串：不该被记成英文词
    engine.set_input("kaifarust");
    assert_eq!(engine.take_raw(), "kaifarust");
    engine.set_input("kaifarust");
    let query = engine.query().unwrap();
    assert!(
        !query
            .candidates
            .items
            .iter()
            .any(|c| c.kind == CandidateKind::English && c.text == "kaifarust"),
        "失败的混输不该进个人英文词表：{:?}",
        query.candidates.items.first(),
    );
    assert_eq!(query.candidates.items[0].text, "开发rust");

    // 就算个人表里已经有这条（老用户攒下的），混输那条路也要照走
    let polluted = WordList::parse("kaifarust\tkaifarust\t1\n").unwrap();
    struct Polluted(WordList);
    impl Learner for Polluted {
        fn record(&mut self, _candidate: &Candidate) {}

        fn weight(&self, _text: &str) -> u32 {
            0
        }

        fn user_english(&self) -> Option<&WordList> {
            Some(&self.0)
        }
    }
    let words = WordList::parse("rust\trust\t3740\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(SAMPLE).unwrap())
        .with_english(words)
        .with_learner(Box::new(Polluted(polluted)));
    engine.set_input("kaifarust");
    assert_eq!(engine.query().unwrap().candidates.items[0].text, "开发rust");
}

/// 英文夹在中间的整串（`kaifarustdaima`）原样上屏也不学成英文词。
///
/// 上一个测试那条守卫靠 `split_english_tail`，只看得见句尾的英文；英文在中间时它返回 `None`，
/// 于是整串照学不误——用户表里 `yongdockerbushuhenfangbian` 就是这么来的，学完还会顶到候选第一位。
/// 这里靠的是英文词的长度上限。
#[test]
fn a_long_raw_commit_with_english_in_the_middle_is_not_learned() {
    struct Recorder(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl Learner for Recorder {
        fn record(&mut self, _candidate: &Candidate) {}

        fn weight(&self, _text: &str) -> u32 {
            0
        }

        fn learn_english(&mut self, word: &str) {
            self.0.lock().unwrap().push(word.to_owned());
        }
    }

    let learned = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let words = WordList::parse("rust\trust\t3740\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(SAMPLE).unwrap())
        .with_english(words)
        .with_learner(Box::new(Recorder(learned.clone())));

    // 英文夹在中间：`split_english_tail` 看不见 rust，只有长度上限拦得住
    engine.set_input("yongdockerbushuhenfangbian");
    assert_eq!(engine.take_raw(), "yongdockerbushuhenfangbian");
    // 短的英文词照学不误
    engine.set_input("kubectl");
    assert_eq!(engine.take_raw(), "kubectl");

    assert_eq!(
        *learned.lock().unwrap(),
        vec!["kubectl".to_owned()],
        "只有真正像一个词的才该进个人英文词表"
    );
}

/// 末位落单声母正好是英文词的最后一个字母时（`henhaobook`），英文词内部换位凑出的残尾拼音
/// （`book` → `…o/bo/k…`）不得被当成拼写纠正：落单声母进词图后原样多读一个位置，残尾对残尾
/// 就能靠字频赢过原样，把「拼音头 + 英文词」整条挤掉（很好book 退化成 很好哦伯克）。见 #619。
#[test]
fn an_unfinished_correction_does_not_push_the_english_tail_away() {
    let dictionary = Dictionary::parse(
        "很好\then hao\t900000\n很\then\t800000\n好\thao\t800000\n\
         波\tbo\t5000\n哦\to\t100\n口\tkou\t5000\n空\tkong\t5000\n克\tke\t5000\n",
    )
    .unwrap();
    let words = WordList::parse("book\tbook\t5000\n").unwrap();
    let mut engine = Engine::new(dictionary).with_english(words);
    engine.set_input("henhaobook");
    let query = engine.query().unwrap();
    assert!(query.correction.is_none(), "残尾换位不该触发拼写纠正");
    assert_eq!(query.candidates.items[0].text, "很好book");
    assert_eq!(query.candidates.items[0].kind, CandidateKind::Sentence);
}

/// 英文尾段与整段拼音比分时，拼音读法按整句挑的切分来算：切分器打平时贪心取的 `zheng cen an ti` 读出 政策安提，
/// 拿它去比会让 解决政策anti 赢、正确的 政策难题 连候选都没有。
#[test]
fn the_pinyin_reading_competes_with_its_best_segmentation() {
    const DICT: &str = concat!(
        "政策\tzheng ce\t50000\n难题\tnan ti\t20000\n岑\tcen\t50\n安\tan\t30000\n",
        "提\tti\t30000\n政\tzheng\t3000\n"
    );
    let words = WordList::parse("anti\tanti\t6000\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap()).with_english(words);
    engine.set_input("zhengcenanti");
    let all = texts_of(&engine);
    assert_eq!(all[0], "政策难题", "{all:?}");
}

/// 英文尾段胜出时，主词库里覆盖整段的单个中文词（如 `nailong` → 奶龙）不能因为词级只查头段而被整句兜底吞掉；
/// 用户明确选过它（或逐字选出过它）之后，下次打 `nailong` 直接按拼音读并排第一位，不再被 `那long` 截断。
#[test]
fn english_tail_keeps_plain_word_fallback_and_yields_once_chosen() {
    // 词典总频拉到千万级，使低频词 奶龙 与散字 龙 的静态分低于高频英文词 long，复现冷启动 那long 胜出
    const DICT: &str = concat!(
        "的\tde\t10000000\n那\tnai\t500000\n奶\tnai\t1000\n龙\tlong\t100\n",
        "奶龙\tnai long\t5\n",
    );
    let words = WordList::parse("long\tlong\t6500\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_english(words)
        .with_learner(Box::new(WordLearner::default()));

    // 冷启动：那long 靠高英文词频胜出，但词库整词 奶龙 仍在第二位可见，不会被蒸发
    engine.set_input("nailong");
    let all = texts_of(&engine);
    assert_eq!(all[0], "那long", "{all:?}");
    assert_eq!(all[1], "奶龙", "{all:?}");

    // 选过一次 奶龙 后：下次打 nailong 直接走拼音读法并排首位
    let nailong = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "奶龙")
        .unwrap();
    assert_eq!(engine.commit(&nailong), "奶龙");
    engine.note_passthrough('\n');

    engine.set_input("nailong");
    let all = texts_of(&engine);
    assert_eq!(all[0], "奶龙", "{all:?}");
}

/// 拼出来的短整句没有词典条目，改选过一次后同样按拼音读，不再被高频英文尾段截断。
#[test]
fn chosen_short_sentence_overrides_the_english_tail_on_next_input() {
    const DICT: &str = "的\tde\t10000000\n看\tkan\t500000\n剧\tju\t100\n呢\tne\t1000\n";
    let words = WordList::parse("June\tjune\t6500\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_english(words)
        .with_learner(Box::new(WordLearner::default()));

    engine.set_input("kanjune");
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "看June");
    assert_eq!(items[1].text, "看剧呢");
    assert_eq!(items[1].kind, CandidateKind::Sentence);
    engine.commit(&items[1]);
    engine.note_passthrough('\n');

    engine.set_input("kanjune");
    assert_eq!(texts_of(&engine)[0], "看剧呢");

    // 只认这一串键：别的句子照旧比分
    engine.set_input("kankanjune");
    assert_eq!(texts_of(&engine)[0], "看看June");
}

/// 逐字选出自造词（主词库里原本没有）后，下次打完整拼音不再被高频英文尾段截断。
#[test]
fn split_picked_user_word_overrides_english_tail_on_next_input() {
    const DICT: &str = "的\tde\t10000000\n那\tnai\t500000\n奶\tnai\t1000\n龙\tlong\t100\n";
    let words = WordList::parse("long\tlong\t6500\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_english(words)
        .with_learner(Box::new(WordLearner::default()));

    engine.set_input("nailong");
    assert_eq!(texts_of(&engine)[0], "那long");
    let nai = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "奶")
        .unwrap();
    engine.commit(&nai);
    let long = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "龙")
        .unwrap();
    assert_eq!(engine.commit(&long), "奶龙");
    engine.note_passthrough('\n');

    engine.set_input("nailong");
    assert_eq!(texts_of(&engine)[0], "奶龙");
}

/// 语言模型不认识的词库精确词，只要用户在该键串下选过，敲错变体（如 `nai` → `hai` 的 海龙）就不再压过它。
#[test]
fn chosen_exact_word_is_not_overridden_by_a_typo_sentence() {
    struct HailongModel;

    impl LanguageModel for HailongModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            match word {
                "海龙" => Some(-3.0),
                "奶" => Some(-12.0),
                "龙" => Some(-10.0),
                _ => None,
            }
        }
    }

    const DICT: &str = "奶龙\tnai long\t5\n海龙\thai long\t500000\n奶\tnai\t1000\n龙\tlong\t1000\n";
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_language_model(Box::new(HailongModel))
        .with_learner(Box::new(WordLearner::default()));

    // 冷启动模型只认识 海龙，允许敲错变体胜出
    engine.set_input("nailong");
    assert_eq!(texts_of(&engine)[0], "海龙");
    let nailong = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "奶龙")
        .unwrap();
    engine.commit(&nailong);
    engine.note_passthrough('\n');

    // 选过 奶龙 后：精确读音词不再被敲错变体 海龙 压下去
    engine.set_input("nailong");
    assert_eq!(texts_of(&engine)[0], "奶龙");
}

/// 句末中英混输的中文头段完整且原样读得通时，不该被敲错变体静默改写：
/// 即使用户高频打过 `我在`，`woairust` / `woaigithub` 仍应出 `我爱rust` / `我爱GitHub` 而非 `我在rust`。
#[test]
fn mixed_tail_keeps_credible_typed_head_instead_of_typo_rewriting() {
    const DICT: &str = "我\two\t900000\n爱\tai\t50000\n在\tzai\t500000\n我爱\two ai\t50000\n我在\two zai\t500000\n";
    let words = WordList::parse("rust\trust\t3740\nGitHub\tgithub\t4800\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_english(words)
        .with_learner(Box::new(WordLearner::default()));

    // 模拟高频使用 我在，令 我在 在个人权重与词频上大幅领先 我爱
    for _ in 0..20 {
        engine.set_input("wozai");
        let wozai = engine.query().unwrap().candidates.items[0].clone();
        assert_eq!(wozai.text, "我在");
        engine.commit(&wozai);
    }

    for (input, expected) in [("woairust", "我爱rust"), ("woaigithub", "我爱GitHub")] {
        engine.set_input(input);
        let first = engine.query().unwrap().candidates.items[0].clone();
        assert_eq!(first.text, expected, "{input} 不应被纠错成 我在…");
        assert_eq!(engine.commit(&first), expected);
        assert!(engine.composition().is_empty());
    }
}

/// 4+ 字母英文尾（`woairust`）与靠多处简拼硬凑的纯拼音（`ru s… t…` → 如上图）比分时应胜出；
/// 两字母缩写尾（`kanyixx`）不触发简拼扣分，避免把 `看一下下` 误切成 `看一XX`。
#[test]
fn abbreviated_plain_reading_yields_to_four_letter_english_tail_but_not_two_letter_abbr() {
    struct RushangtuModel;

    impl LanguageModel for RushangtuModel {
        fn log_prob(&self, _previous: Option<&str>, word: &str) -> Option<f64> {
            match word {
                "我爱" => Some(-10.1),
                "如上图" => Some(-13.5),
                "看" => Some(-6.0),
                "一下" => Some(-5.5),
                "一下下" => Some(-11.0),
                "一" => Some(-4.5),
                "下" => Some(-5.5),
                _ => None,
            }
        }
    }

    const DICT: &str = "我\two\t900000\n爱\tai\t50000\n我爱\two ai\t50000\n\
        如上图\tru shang tu\t80000\n如\tru\t20000\n上\tshang\t20000\n图\ttu\t20000\n\
        看\tkan\t90000\n一\tyi\t90000\n下\txia\t90000\n一下\tyi xia\t80000\n一下下\tyi xia xia\t30000\n";
    let words = WordList::parse("rust\trust\t3740\nXX\txx\t3500\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_language_model(Box::new(RushangtuModel))
        .with_english(words);

    engine.set_input("woairust");
    let items = texts_of(&engine);
    assert_eq!(items[0], "我爱rust");
    assert_eq!(items[1], "我爱如上图");

    engine.set_input("kanyixx");
    assert_eq!(texts_of(&engine)[0], "看一下下");
}

#[test]
fn exact_english_tail_and_spelling_correction_compete() {
    let dictionary = Dictionary::parse(concat!(
        "会消耗多少\thui xiao hao duo shao\t10000\n我\two\t10\n啃\tken\t1\n",
        "我想学好\two xiang xue hao\t10000\n是的\tshi de\t10000\n应该\tying gai\t10000\n",
    ))
    .unwrap();
    let english = WordList::parse(
        "token\ttoken\t5500\nrust\trust\t4500\nID\tid\t5000\nde\tde\t4000\nAGI\tagi\t4000\n",
    )
    .unwrap();
    let mut engine = Engine::new(dictionary).with_english(english);
    for (input, expected, corrected) in [
        ("huixiaohaoduoshaotoken", "会消耗多少token", false),
        ("woxiangxuehaorust", "我想学好rust", false),
        ("shiide", "是的", true),
        ("yingagi", "应该", true),
    ] {
        engine.set_input(input);
        let query = engine.query().unwrap();
        assert_eq!(query.correction.is_some(), corrected, "{input}");
        let first = &query.candidates.items[0];
        assert_eq!(first.text, expected);
        assert_eq!(engine.commit(first), expected);
        assert!(engine.composition().is_empty());
    }
}

#[test]
fn high_scoring_correction_can_beat_a_long_exact_tail() {
    let dictionary =
        Dictionary::parse("我的\two de\t10\n我的我肯\two de wo ken\t999000\n").unwrap();
    let english = WordList::parse("token\ttoken\t3000\n").unwrap();
    let mut engine = Engine::new(dictionary).with_english(english);
    engine.set_input("wodetoken");
    let query = engine.query().unwrap();
    assert!(query.correction.is_some());
    assert_eq!(query.candidates.items[0].text, "我的我肯");
}

#[test]
fn learned_short_english_tail_does_not_block_spelling_correction() {
    let dictionary = Dictionary::parse("都\tdou\t900000\n抖音\tdou yin\t100\n").unwrap();
    let english = WordList::parse("in\tin\t7500\n").unwrap();
    let mut engine = Engine::new(dictionary)
        .with_english(english)
        .with_learner(Box::new(EnglishLearner::default()));

    engine.set_input("douin");
    assert_eq!(texts_of(&engine)[0], "抖音");
    engine.set_input("in");
    assert_eq!(engine.take_raw(), "in");
    assert_eq!(engine.learner.user_english().unwrap().get("in"), Some("in"));

    engine.set_input("douin");
    let query = engine.query().unwrap();
    assert_eq!(query.correction.as_ref().unwrap().corrected, "douyin");
    let first = &query.candidates.items[0];
    assert_eq!(first.text, "抖音");
    assert_eq!(engine.commit(first), "抖音");
    assert!(engine.composition().is_empty());
}

/// 句末精确英文词 `code` 不应被非邻键替换（`c → w`：`kanyixiacode` → 看一下我的）劫持；
/// 全大写缩写尾 `ID` / `IP` 不应被吞并 `de+i → dei` 再留落单残缺声母（`wo dei d…` 我得多）的纯拼音压过。
#[test]
fn non_adjacent_substitution_and_boundary_crossed_partial_do_not_hijack_english_tail() {
    struct StaticLm;
    impl LanguageModel for StaticLm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "看一下") => Some(-11.4),
                (Some("看一下"), "我的") => Some(-5.0),
                (None, "我的") => Some(-7.3),
                (None, "我") => Some(-5.0),
                (Some("我"), "得") => Some(-6.0),
                (Some("得"), "多") => Some(-6.1),
                (Some("我"), "得票") => Some(-12.6),
                _ => None,
            }
        }
    }
    const DICT: &str = concat!(
        "看一下\tkan yi xia\t50000\n",
        "我的\two de\t500000\n",
        "我\two\t900000\n",
        "的\tde\t800000\n",
        "得\tdei\t200000\n",
        "多\tduo\t200000\n",
        "得票\tdei piao\t100000\n",
    );
    let english = WordList::parse("code\tcode\t5080\nID\tid\t4610\nIP\tip\t4040\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_language_model(Box::new(StaticLm))
        .with_english(english);

    for (input, expected) in [
        ("kanyixiacode", "看一下code"),
        ("wodeid", "我的ID"),
        ("wodeip", "我的IP"),
    ] {
        engine.set_input(input);
        let q = engine.query().unwrap();
        assert!(q.correction.is_none(), "{input} 不应被误纠错");
        assert_eq!(q.candidates.items[0].text, expected, "{input}");
    }
}

/// 个人高频词把整句拉到静态语言模型不认识的短语上（高频「不就是」让 `bujiuss` 走 `不就是+说`）时，
/// 混输比分仍按纯静态路径算，「不就是说」不输给「不急USS」。
#[test]
fn personal_oov_phrase_weight_does_not_make_bujiuss_lose_to_uss() {
    struct StaticLm;
    impl LanguageModel for StaticLm {
        fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
            match (previous, word) {
                (None, "不急") => Some(-11.5),
                (None, "不") => Some(-4.5),
                (Some("不"), "就是") => Some(-5.5),
                (Some("就是"), "说") => Some(-6.5),
                (Some("不就是"), "说") => Some(-6.5),
                // 注意：静态 LM 不认识短语层节点 "不就是"（返回 None → 兜底大幅负分）
                _ => None,
            }
        }
    }
    struct HeavyPhraseLearner;
    impl Learner for HeavyPhraseLearner {
        fn record(&mut self, _: &Candidate) {}
        fn weight(&self, word: &str) -> u32 {
            if word == "不就是" { 500 } else { 0 }
        }
    }

    const DICT: &str = concat!(
        "不急\tbu ji\t10000\n",
        "不就是\tbu jiu shi\t50000\n",
        "不\tbu\t900000\n",
        "就是\tjiu shi\t800000\n",
        "说\tshuo\t700000\n",
    );
    let english = WordList::parse("USS\tuss\t3450\n").unwrap();
    let mut engine = Engine::new(Dictionary::parse(DICT).unwrap())
        .with_language_model(Box::new(StaticLm))
        .with_english(english)
        .with_learner(Box::new(HeavyPhraseLearner));

    engine.set_input("bujiuss");
    let q = engine.query().unwrap();
    assert_eq!(q.candidates.items[0].text, "不就是说");
}
