//! 提示词拼装的测试。

use super::*;

fn request(pinyin: &str, want_sentence: bool) -> PredictionRequest {
    PredictionRequest {
        sequence: 1,
        manual: false,
        kind: PredictionKind::Compose,
        before: "我们今天".into(),
        after: String::new(),
        pinyin: pinyin.into(),
        letters: pinyin.replace('\'', ""),
        syllables: 2,
        candidates: vec!["张涛".into(), "张贴".into()],
        guess: String::new(),
        max_items: 2,
        want_sentence,
        text: String::new(),
        source_language: String::new(),
        target_language: String::new(),
    }
}

#[test]
fn user_prompt_is_the_request_as_json() {
    let prompt = user_prompt(&request("zhang'tao", true));
    assert!(prompt.contains("\"letters\":\"zhangtao\""));
    assert!(prompt.contains("\"pinyin\":\"zhang'tao\""));
    assert!(prompt.contains("\"syllables\":2"));
    assert!(prompt.contains("\"local_candidates\":[\"张涛\",\"张贴\"]"));
}

#[test]
fn reply_keeps_words_with_pinyin_and_drops_the_local_first() {
    let reply = r#"{"words": [{"text": "账套", "pinyin": "zhang tao"}, {"text": "张涛", "pinyin": "zhang tao"},
        {"text": "涨停", "pinyin": ""}, {"text": " 章台 ", "pinyin": "Zhang'Tai"}, {"text": "张套", "pinyin": "zhang tao"}],
        "sentence": " 账套已经建好了\n"}"#;
    let parsed = parse_reply(reply, &request("zhang'tao", true));
    let texts: Vec<(&str, Vec<&str>)> = parsed
        .words
        .iter()
        .map(|w| {
            (
                w.text.as_str(),
                w.syllables.iter().map(String::as_str).collect(),
            )
        })
        .collect();
    assert_eq!(
        texts,
        [
            ("账套", vec!["zhang", "tao"]),
            ("章台", vec!["zhang", "tai"])
        ]
    );
    assert_eq!(parsed.sentence.as_deref(), Some("账套已经建好了"));
    // 没要整句就不收
    assert_eq!(
        parse_reply(reply, &request("zhang'tao", false)).sentence,
        None
    );
    // 整句里抄了 before 的，去掉重叠部分
    let echoed = r#"{"words": [], "sentence": "我们今天账套已经建好了"}"#;
    assert_eq!(
        parse_reply(echoed, &request("zhang'tao", true))
            .sentence
            .as_deref(),
        Some("账套已经建好了")
    );
    let partial = r#"{"words": [], "sentence": "今天账套已经建好了"}"#;
    assert_eq!(
        parse_reply(partial, &request("zhang'tao", true))
            .sentence
            .as_deref(),
        Some("账套已经建好了")
    );
}

#[test]
fn question_replies_keep_answers_with_readings() {
    let mut question = request("san'ge'mu", false);
    question.kind = PredictionKind::Question;
    question.candidates.clear();
    assert!(user_prompt(&question).contains("\"letters\":\"sangemu\""));
    assert!(!user_prompt(&question).contains("before"));
    let reply = r#"{"answers": [{"text": "森", "pinyin": "sēn"}, {"text": "森", "pinyin": "sēn"}, {"text": "巴黎", "pinyin": ""}]}"#;
    let parsed = parse_reply(reply, &question);
    assert_eq!(parsed.words.len(), 2);
    assert_eq!(parsed.words[0].text, "森");
    assert_eq!(parsed.words[0].reading.as_deref(), Some("sēn"));
    assert!(parsed.words[0].syllables.is_empty());
    assert_eq!(parsed.words[1].reading, None);
    assert_eq!(parsed.sentence, None);
}

#[test]
fn garbage_replies_are_empty() {
    assert_eq!(
        parse_reply("not json", &request("k", false)),
        Reply::default()
    );
    assert_eq!(
        parse_reply(r#"{"foo": 1}"#, &request("zt", false)),
        Reply::default()
    );
}

#[test]
fn translate_requests_use_their_own_prompt_and_keep_the_translation() {
    let mut translate = request("", false);
    translate.kind = PredictionKind::Translate;
    translate.text = "我想去吃饭".to_owned();
    translate.target_language = "en".to_owned();
    assert_eq!(system_prompt(&translate), TRANSLATE_SYSTEM_PROMPT);
    let single_prompt = user_prompt(&translate);
    assert!(single_prompt.contains("\"target_language\":\"en\""));
    assert!(!single_prompt.contains("source_language"));
    translate.source_language = "ja".to_owned();
    let pair_prompt = user_prompt(&translate);
    assert!(pair_prompt.contains("\"source_language\":\"ja\""));
    assert!(pair_prompt.contains("\"target_language\":\"en\""));
    let reply = parse_reply(r#"{"sentence": "  I want to go eat.\n"}"#, &translate);
    assert_eq!(reply.sentence.as_deref(), Some("I want to go eat."));
    assert!(reply.words.is_empty());
    assert!(
        parse_reply(r#"{"sentence": ""}"#, &translate)
            .sentence
            .is_none()
    );
}

#[test]
fn candidate_translation_uses_a_dictionary_prompt_and_keeps_optional_part_of_speech() {
    let mut translate = request("", false);
    translate.kind = PredictionKind::CandidateTranslation;
    translate.text = "开发".to_owned();
    translate.target_language = "de".to_owned();

    assert_eq!(
        system_prompt(&translate),
        CANDIDATE_TRANSLATION_SYSTEM_PROMPT
    );
    assert!(CANDIDATE_TRANSLATION_SYSTEM_PROMPT.contains("名词首字母必须大写"));
    assert!(CANDIDATE_TRANSLATION_SYSTEM_PROMPT.contains("ä/ö/ü 与 ß"));
    assert!(CANDIDATE_TRANSLATION_SYSTEM_PROMPT.contains("ae/oe/ue/ss"));
    let user = user_prompt(&translate);
    assert!(user.contains("\"text\":\"开发\""));
    assert!(user.contains("\"target_language\":\"de\""));
    let reply = parse_reply(r#"{"sentence":"Entwicklung","pos":"n."}"#, &translate);
    assert_eq!(reply.sentence.as_deref(), Some("n.\tEntwicklung"));
    assert_eq!(
        parse_reply(r#"{"sentence":"Entwicklung"}"#, &translate)
            .sentence
            .as_deref(),
        Some("Entwicklung")
    );
    assert_eq!(
        parse_reply(r#"{"sentence":"Entwicklung","pos":"other"}"#, &translate)
            .sentence
            .as_deref(),
        Some("Entwicklung")
    );
    assert!(
        parse_reply(r#"{"sentence":""}"#, &translate)
            .sentence
            .is_none()
    );
}

#[test]
fn candidate_translation_lowercases_sentence_style_languages() {
    for (language, generated, expected) in [
        ("en", "Development", "development"),
        ("es", "Desarrollo", "desarrollo"),
        ("vi", "Tôi là", "tôi là"),
    ] {
        let mut request = request("", false);
        request.kind = PredictionKind::CandidateTranslation;
        request.text = "我是".to_owned();
        request.target_language = language.to_owned();
        let content = format!(r#"{{"sentence":"{generated}","pos":"phr."}}"#);
        let reply = parse_reply(&content, &request);
        assert_eq!(
            reply.sentence.as_deref(),
            Some(format!("phr.\t{expected}").as_str())
        );
    }

    let mut request = request("", false);
    request.kind = PredictionKind::CandidateTranslation;
    request.text = "开发".to_owned();
    request.target_language = "de".to_owned();
    let reply = parse_reply(r#"{"sentence":"Entwicklung","pos":"n."}"#, &request);
    assert_eq!(reply.sentence.as_deref(), Some("n.\tEntwicklung"));
}

#[test]
fn translate_prompt_lists_every_supported_language() {
    // 与 Language 枚举保持同步：新增学习语言时提示词必须一起加。
    for (code, name) in [
        ("zh", "中文"),
        ("en", "英语"),
        ("ja", "日语"),
        ("es", "西班牙语"),
        ("vi", "越南语"),
        ("de", "德语"),
    ] {
        assert!(
            TRANSLATE_SYSTEM_PROMPT.contains(&format!("{code} {name}")),
            "翻译系统提示应列出 {code} {name}"
        );
    }
}
