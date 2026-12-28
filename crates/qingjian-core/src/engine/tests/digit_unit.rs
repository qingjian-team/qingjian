//! 紧邻数字上下文与常用单位局部加分的端到端测试。

use super::*;

fn unit_dict() -> Dictionary {
    Dictionary::parse(
        "苗\tmiao\t90000\n秒\tmiao\t40000\n妙\tmiao\t30000\n\
         原\tyuan\t90000\n元\tyuan\t40000\n\
         功力\tgong li\t90000\n公斤\tgong jin\t40000\n共进\tgong jin\t90000\n\
         分众\tfen zhong\t90000\n分钟\tfen zhong\t40000\n\
         密\tmi\t90000\n米\tmi\t40000\n\
         禾\the\t90000\n",
    )
    .unwrap()
}

/// 两台独立 Engine 对照：无前文打 `miao` 首选「苗」，先透传 `'3'` 再打 `miao` 首选「秒」。
#[test]
fn adjacent_digit_promotes_unit_on_independent_engines() {
    let mut plain = Engine::new(unit_dict());
    plain.set_input("miao");
    assert_eq!(texts_of(&plain)[0], "苗");

    let mut after_digit = Engine::new(unit_dict());
    after_digit.note_passthrough('3');
    after_digit.set_input("miao");
    assert_eq!(texts_of(&after_digit)[0], "秒");
}

/// 逐键 `push` 期间数字上下文保持稳定（按 `m` 不清掉，且未拼满 `miao` 时不提前加分）；
/// 选词上屏中文后失效，不因选词数字键或退格误复活；数字后的半角小数点逻辑完好保留。
#[test]
fn key_by_key_push_keeps_digit_context_and_preserves_decimal_period() {
    let mut engine = Engine::new(unit_dict());
    engine.note_passthrough('3');
    // 数字后的 `.` 保持半角（`punctuate('.')` 返回 `None`，壳透传 `.`）
    assert_eq!(engine.punctuate('.'), None);
    engine.note_passthrough('.');
    engine.note_passthrough('5');
    // 逐键输入 `miao`
    engine.push('m');
    assert_eq!(
        texts_of(&engine)[0],
        "密",
        "仅按 m 不应把不完整音节的 秒 提到首位"
    );
    // 已经进入组拼后，`.` 仍按中文句号转换，不破坏原有标点规则
    assert_eq!(engine.punctuate('.'), Some("。"));
    // 重新从 `3.5` 逐键打完整 `miao`
    engine.clear();
    engine.note_passthrough('3');
    assert_eq!(engine.punctuate('.'), None);
    engine.note_passthrough('.');
    engine.note_passthrough('5');
    for c in "miao".chars() {
        engine.push(c);
    }
    let items = engine.query().unwrap().candidates.items;
    assert_eq!(items[0].text, "秒", "{items:?}");

    // 模拟选词数字键上屏中文（壳调 commit 而不调 note_passthrough）：之后不再处于数字上下文
    let picked = items[0].clone();
    assert_eq!(engine.commit(&picked), "秒");
    engine.set_input("miao");
    assert_eq!(texts_of(&engine)[0], "苗");
    // 中文上屏后再退格，不复活之前的 `3.5`
    engine.clear();
    engine.note_backspace();
    engine.set_input("miao");
    assert_eq!(texts_of(&engine)[0], "苗");
}

/// 覆盖全角数字、小数、常用多字单位，以及换行、移动、失焦、删除、非数字透传、版本号与英文编号排除。
#[test]
fn handles_full_width_decimals_invalidations_and_exclusions() {
    // 1. 全角数字与小数（透传路径）
    for seq in ["３", "3.5", "３．５", "12"] {
        let mut engine = Engine::new(unit_dict());
        for c in seq.chars() {
            engine.note_passthrough(c);
        }
        engine.set_input("miao");
        assert_eq!(texts_of(&engine)[0], "秒", "passthrough={seq}");
    }

    // 2. 常用单位（分钟、米、公斤、元）均按词表命中提权
    for (input, want) in [
        ("fenzhong", "分钟"),
        ("mi", "米"),
        ("gongjin", "公斤"),
        ("yuan", "元"),
    ] {
        let mut engine = Engine::new(unit_dict());
        engine.note_passthrough('3');
        engine.set_input(input);
        assert_eq!(texts_of(&engine)[0], want, "input={input}");
    }

    // 3. 换行、移动、失焦、换输入框、删除、非数字透传均失效
    type Invalidate = fn(&mut Engine);
    let invalidations: &[(&str, Invalidate)] = &[
        ("newline", |e| e.note_passthrough('\n')),
        ("caret_moved", Engine::note_caret_moved),
        ("break_chain", Engine::break_chain),
        ("enter_input_box", Engine::enter_input_box),
        ("backspace", Engine::note_backspace),
        ("space", |e| e.note_passthrough(' ')),
        ("punctuate", |e| {
            let _ = e.punctuate(',');
        }),
    ];
    for &(name, action) in invalidations {
        let mut engine = Engine::new(unit_dict());
        engine.note_passthrough('3');
        action(&mut engine);
        engine.set_input("miao");
        assert_eq!(texts_of(&engine)[0], "苗", "invalidation={name}");
    }

    // 4. 禾 + miao、版本号与英文编号不误触发（透传与光标前文两条路径一致）
    for seq in ["禾", "v1.3", "1.2.3", "HTTP2", "UTF-8", "foo_2", "3."] {
        let mut via_passthrough = Engine::new(unit_dict());
        for c in seq.chars() {
            via_passthrough.note_passthrough(c);
        }
        via_passthrough.set_input("miao");
        assert_eq!(texts_of(&via_passthrough)[0], "苗", "passthrough={seq}");

        let mut via_surrounding = Engine::new(unit_dict());
        via_surrounding.set_rescoring_context(Some(seq.to_owned()));
        via_surrounding.set_input("miao");
        assert_eq!(texts_of(&via_surrounding)[0], "苗", "surrounding={seq}");
    }
}

/// 光标前文优先于自己记的字符；平时选过别的同音字，数字后面仍先出单位；数字两侧的中文不记成词对。
#[test]
fn surrounding_text_beats_the_cache_and_earlier_choices_do_not_hold_units_back() {
    type TransitionLog = Arc<Mutex<Vec<(Option<String>, String)>>>;
    #[derive(Default)]
    struct SpyLearner {
        choices: HashMap<(String, String), u32>,
        transitions: TransitionLog,
    }
    impl Learner for SpyLearner {
        fn record(&mut self, _candidate: &Candidate) {}
        fn weight(&self, _text: &str) -> u32 {
            0
        }
        fn record_choice(&mut self, input: &str, _reading: &str, text: &str) {
            *self
                .choices
                .entry((input.to_owned(), text.to_owned()))
                .or_insert(0) += 1;
        }
        fn choice_weight(&self, input: &str, text: &str) -> u32 {
            self.choices
                .get(&(input.to_owned(), text.to_owned()))
                .copied()
                .unwrap_or(0)
        }
        fn record_transition(
            &mut self,
            context: crate::sentence::Context<'_>,
            word: &str,
            _times: u32,
        ) {
            self.transitions
                .lock()
                .unwrap()
                .push((context.previous.map(str::to_owned), word.to_owned()));
        }
    }

    // 1. 新鲜光标前文（"禾" / ""）压过旧缓存（'3'）
    let mut engine = Engine::new(unit_dict());
    engine.note_passthrough('3');
    engine.set_rescoring_context(Some("禾".to_owned()));
    engine.set_input("miao");
    assert_eq!(texts_of(&engine)[0], "苗");
    engine.set_rescoring_context(Some(String::new()));
    engine.set_input("miao");
    assert_eq!(texts_of(&engine)[0], "苗");
    engine.set_rescoring_context(Some("等了3.5".to_owned()));
    engine.set_input("miao");
    assert_eq!(texts_of(&engine)[0], "秒");

    // 2. 选过「苗」：没有数字时它在前，紧接数字时先出「秒」
    let transitions = Arc::new(Mutex::new(Vec::new()));
    let mut engine = Engine::new(unit_dict()).with_learner(Box::new(SpyLearner {
        choices: HashMap::new(),
        transitions: Arc::clone(&transitions),
    }));
    engine.set_input("miao");
    let miao = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(miao.text, "苗");
    engine.commit(&miao);
    engine.set_input("miao");
    assert_eq!(texts_of(&engine)[0], "苗");
    engine.clear();
    engine.note_passthrough('3');
    engine.set_input("miao");
    assert_eq!(texts_of(&engine)[0], "秒");

    // 3. 禾 → 透传 '3' → 上屏 秒：链已在透传时断开，不得写入 (禾, 秒) 或 (3, 秒)
    transitions.lock().unwrap().clear();
    let mut chain_engine = Engine::new(unit_dict()).with_learner(Box::new(SpyLearner {
        choices: HashMap::new(),
        transitions: Arc::clone(&transitions),
    }));
    chain_engine.set_input("he");
    let he = chain_engine.query().unwrap().candidates.items[0].clone();
    chain_engine.commit(&he);
    chain_engine.note_passthrough('3');
    chain_engine.set_input("miao");
    let miao_sec = chain_engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(miao_sec.text, "秒");
    chain_engine.commit(&miao_sec);
    let recorded = transitions.lock().unwrap().clone();
    assert_eq!(
        recorded,
        vec![(None, "禾".to_owned()), (None, "秒".to_owned())]
    );
}
