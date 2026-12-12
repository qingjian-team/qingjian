//! 自动空格：与上文交界补空格、补的空格记成直通、不知道上文时不补。

use super::*;

fn spaced_engine() -> Engine {
    let mut engine = engine();
    engine.set_auto_space(true);
    engine
}

fn commit_kaifa(engine: &mut Engine) -> String {
    engine.set_input("kaifa");
    let kaifa = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "开发")
        .unwrap();
    engine.commit(&kaifa)
}

#[test]
fn chinese_after_latin_gets_a_leading_space() {
    let mut engine = spaced_engine();
    engine.note_passthrough('G');
    engine.note_passthrough('o');
    assert_eq!(commit_kaifa(&mut engine), " 开发");
}

#[test]
fn off_by_default() {
    let mut engine = engine();
    engine.note_passthrough('G');
    assert_eq!(commit_kaifa(&mut engine), "开发");
}

#[test]
fn raw_latin_after_chinese_gets_a_leading_space() {
    let mut engine = spaced_engine();
    commit_kaifa(&mut engine);
    engine.set_input("go");
    assert_eq!(engine.take_raw(), " go");
}

#[test]
fn digit_passthrough_after_chinese() {
    let mut engine = spaced_engine();
    commit_kaifa(&mut engine);
    assert!(engine.auto_space_before("3"));
    engine.note_passthrough('3');
    assert!(!engine.auto_space_before("0"));
}

#[test]
fn existing_space_or_punctuation_is_not_doubled() {
    let mut engine = spaced_engine();
    commit_kaifa(&mut engine);
    engine.note_passthrough(' ');
    assert!(!engine.auto_space_before("G"));
    engine.note_passthrough('，');
    assert!(!engine.auto_space_before("G"));
}

#[test]
fn first_commit_uses_application_context() {
    let mut engine = spaced_engine();
    engine.set_rescoring_context(Some("你好".to_owned()));
    engine.set_input("go");
    assert_eq!(engine.take_raw(), " go");
}

#[test]
fn unknown_context_adds_nothing() {
    let mut engine = spaced_engine();
    commit_kaifa(&mut engine);
    engine.break_chain();
    assert!(!engine.auto_space_before("3"));
    engine.set_rescoring_context(None);
    engine.set_input("go");
    assert_eq!(engine.take_raw(), "go");
}

/// 插入符被方向键挪走后，上文不再是刚上屏的字，不补空格（#1007）。
#[test]
fn caret_move_forgets_the_previous_char() {
    let mut engine = spaced_engine();
    commit_kaifa(&mut engine);
    engine.caret_moved();
    assert!(!engine.auto_space_before("3"));
}

#[test]
fn partly_erased_commit_is_unknown() {
    let mut engine = spaced_engine();
    commit_kaifa(&mut engine);
    engine.note_backspace();
    assert!(!engine.auto_space_before("3"));
}

fn commit_kaifa_translation(engine: &mut Engine) -> Option<String> {
    engine.set_input("kaifa");
    let mut query = engine.query().unwrap();
    engine.annotate(&mut query.candidates);
    let kaifa = query.candidates.items[0].clone();
    engine.commit_translation(&kaifa, 0)
}

#[test]
fn translation_is_spaced_and_becomes_the_context() {
    let mut engine = spaced_engine().with_translator(Box::new(FixedTranslator));
    commit_kaifa(&mut engine);
    assert_eq!(
        commit_kaifa_translation(&mut engine).as_deref(),
        Some(" develop")
    );
    assert!(!engine.auto_space_before("3"));
    assert!(engine.auto_space_before("开"));
}

/// 西文的词与词之间要空格（`hola` 接 `mundo`），自动空格关着也补；汉字后面仍归自动空格管。
#[test]
fn consecutive_translations_are_spaced_without_auto_space() {
    let mut engine = engine().with_translator(Box::new(FixedTranslator));
    assert_eq!(
        commit_kaifa_translation(&mut engine).as_deref(),
        Some("develop")
    );
    assert_eq!(
        commit_kaifa_translation(&mut engine).as_deref(),
        Some(" develop")
    );
    // 退格删掉第二个译词连同补的空格，上文回到第一个译词的末字，下一个照样补
    for _ in 0.." develop".len() {
        engine.note_backspace();
    }
    assert_eq!(
        commit_kaifa_translation(&mut engine).as_deref(),
        Some(" develop")
    );
    commit_kaifa(&mut engine);
    assert_eq!(
        commit_kaifa_translation(&mut engine).as_deref(),
        Some("develop")
    );
}

#[test]
fn custom_phrase_is_committed_verbatim() {
    let mut engine = spaced_engine();
    engine
        .set_custom_phrases(vec![crate::CustomPhrase::new("dk", "用docker部署")])
        .unwrap();
    engine.set_input("dk");
    let phrase = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(engine.commit(&phrase), "用docker部署");
    // 原样上屏的末字照样是上文
    assert!(engine.auto_space_before("3"));
}

fn english_engine(auto_space: bool) -> Engine {
    let words = WordList::parse(
        "very\tvery\t5200\nbusy\tbusy\t4800\ngood\tgood\t5100\nGitHub\tgithub\t3800\ncom\tcom\t4600\npx\tpx\t4100\nare\tare\t5500\nrust\trust\t4200\n",
    )
    .unwrap();
    let mut engine = engine().with_english(words);
    engine.set_auto_space(auto_space);
    engine
}

fn commit_english(engine: &mut Engine, input: &str) -> String {
    engine.set_input(input);
    let word = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.kind == CandidateKind::English && c.text.eq_ignore_ascii_case(input))
        .unwrap_or_else(|| panic!("missing English candidate for {input}"));
    engine.commit(&word)
}

#[test]
fn consecutive_english_candidates_are_spaced_with_and_without_auto_space() {
    let mut off = english_engine(false);
    assert_eq!(commit_kaifa(&mut off), "开发");
    assert_eq!(commit_english(&mut off, "very"), "very");
    assert_eq!(commit_english(&mut off, "busy"), " busy");
    assert_eq!(commit_english(&mut off, "good"), " good");

    let mut on = english_engine(true);
    assert_eq!(commit_kaifa(&mut on), "开发");
    assert_eq!(commit_english(&mut on, "very"), " very");
    assert_eq!(commit_english(&mut on, "busy"), " busy");
    assert_eq!(commit_kaifa(&mut on), " 开发");
}

#[test]
fn consecutive_english_space_tracks_backspace_and_manual_space() {
    let mut engine = english_engine(false);
    assert_eq!(commit_english(&mut engine, "very"), "very");
    assert_eq!(commit_english(&mut engine, "busy"), " busy");

    // 退格只删掉第二个词、留着自动补的空格：再选词不再多补一个空格
    for _ in 0.."busy".len() {
        engine.note_backspace();
    }
    assert_eq!(commit_english(&mut engine, "good"), "good");

    // 连同前面补的空格一起删掉：上文回到 `very`，再选词照样补空格
    for _ in 0.." good".len() {
        engine.note_backspace();
    }
    assert_eq!(commit_english(&mut engine, "busy"), " busy");

    // 只删掉一半时不知道光标前是什么：不插空格
    engine.note_backspace();
    engine.note_backspace();
    assert_eq!(commit_english(&mut engine, "good"), "good");

    // 手动敲了空格再选英文词：不重复补空格
    engine.note_passthrough(' ');
    assert_eq!(commit_english(&mut engine, "very"), "very");
}

#[test]
fn passthrough_punctuation_digits_and_uppercase_do_not_trigger_english_space() {
    for auto_space in [false, true] {
        let mut engine = english_engine(auto_space);
        // 原样上屏 `github` + 直通 `.` + 选 `com` → `github.com`
        engine.set_input("github");
        assert_eq!(engine.take_raw(), "github");
        engine.note_passthrough('.');
        assert_eq!(commit_english(&mut engine, "com"), "com");

        // 选词 `GitHub` + 直通 `.` + 选 `com` → `GitHub.com`
        engine.break_chain();
        assert_eq!(commit_english(&mut engine, "github"), "GitHub");
        engine.note_passthrough('.');
        assert_eq!(commit_english(&mut engine, "com"), "com");

        // 直通数字 `3` + 选 `px` → `3px`（不管自动空格开没开）
        engine.break_chain();
        engine.note_passthrough('3');
        assert_eq!(commit_english(&mut engine, "px"), "px");

        // Shift 临时大写直通 `C` + 选 `are` → `Care`
        engine.break_chain();
        engine.note_passthrough('C');
        assert_eq!(commit_english(&mut engine, "are"), "are");

        // 中文全角标点后面也不补空格
        engine.break_chain();
        assert_eq!(commit_english(&mut engine, "very"), "very");
        assert_eq!(engine.punctuate(','), Some("，"));
        assert_eq!(commit_english(&mut engine, "busy"), "busy");
    }
}

#[test]
fn english_after_mixed_sentence_tail_and_translation_is_spaced() {
    let mut engine = english_engine(false).with_translator(Box::new(FixedTranslator));
    engine.set_input("kaifarust");
    let mixed = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.text == "开发rust")
        .unwrap();
    assert_eq!(engine.commit(&mixed), "开发rust");
    assert_eq!(commit_english(&mut engine, "busy"), " busy");

    engine.break_chain();
    assert_eq!(
        commit_kaifa_translation(&mut engine).as_deref(),
        Some("develop")
    );
    assert_eq!(commit_english(&mut engine, "good"), " good");
}

#[test]
fn break_chain_raw_shortcut_and_custom_phrase_do_not_trigger_english_space() {
    let mut engine = english_engine(false);
    engine
        .set_custom_phrases(vec![crate::CustomPhrase::new("gh", "GitHub")])
        .unwrap();

    // 焦点移走后即使应用前文以字母结尾，也不自作主张补空格（避免在词中间补字时被拆开）
    assert_eq!(commit_english(&mut engine, "very"), "very");
    engine.break_chain();
    engine.set_rescoring_context(Some("very".to_owned()));
    assert_eq!(commit_english(&mut engine, "busy"), "busy");

    // 回车原样上屏不算选词上屏
    engine.break_chain();
    engine.set_input("github");
    assert_eq!(engine.take_raw(), "github");
    assert_eq!(commit_english(&mut engine, "com"), "com");

    // 自定义短语原样上屏，不触发词间空格
    engine.break_chain();
    engine.set_input("gh");
    let phrase = engine.query().unwrap().candidates.items[0].clone();
    assert_eq!(engine.commit(&phrase), "GitHub");
    assert_eq!(commit_english(&mut engine, "com"), "com");

    // 表达式快捷候选（v1+2 → 3）后面选 `px` 不补空格
    engine.break_chain();
    engine.set_input("v1+2");
    let calc = engine
        .query()
        .unwrap()
        .candidates
        .items
        .into_iter()
        .find(|c| c.kind == CandidateKind::Shortcut && c.text == "3")
        .unwrap();
    assert_eq!(engine.commit(&calc), "3");
    assert_eq!(commit_english(&mut engine, "px"), "px");
}

#[test]
fn surrounding_context_overrides_stale_commits_when_shell_skips_passthrough_keys() {
    let mut engine = english_engine(false);
    assert_eq!(commit_english(&mut engine, "very"), "very");

    // 模拟 Windows TSF 组句外不转发空格 / Shift+大写 / 回车 / 退格：recent_commits 停在 `very`，但应用前文已变
    engine.set_rescoring_context(Some("very ".to_owned()));
    assert_eq!(commit_english(&mut engine, "busy"), "busy");

    engine.set_rescoring_context(Some("C".to_owned()));
    assert_eq!(commit_english(&mut engine, "very"), "very");

    engine.set_rescoring_context(Some("very\r\n".to_owned()));
    assert_eq!(commit_english(&mut engine, "good"), "good");

    engine.set_rescoring_context(Some(String::new()));
    assert_eq!(commit_english(&mut engine, "busy"), "busy");

    // 退格在应用里删掉了第二个词连同空格，前文回到 `very`（未走 note_backspace）仍能补空格
    engine.set_rescoring_context(Some("very".to_owned()));
    assert_eq!(commit_english(&mut engine, "good"), " good");

    // 紧接在 `Shift+C` 后选 `are` 得 `Care`，前文末尾就是刚选的 `are`，再选 `good` 照常补空格
    engine.set_rescoring_context(Some("C".to_owned()));
    assert_eq!(commit_english(&mut engine, "are"), "are");
    engine.set_rescoring_context(Some("Care".to_owned()));
    assert_eq!(commit_english(&mut engine, "good"), " good");
}
