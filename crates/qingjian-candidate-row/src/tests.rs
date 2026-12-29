use qingjian_core::{Language, PartOfSpeech, Sense, Translation};

use super::*;

fn candidate_with_gloss() -> Candidate {
    Candidate {
        text: "开发".to_owned(),
        kind: CandidateKind::Chinese,
        syllables: vec!["kai".to_owned(), "fa".to_owned()],
        reading: None,
        translation: Some(Translation::new(
            Language::English,
            vec![Sense {
                part_of_speech: Some(PartOfSpeech::Verb),
                text: "develop".to_owned(),
                reading: None,
                pronunciation: None,
                fresh: false,
            }],
        )),
        aux_code: None,
        comment: None,
        misreading: Vec::new(),
    }
}

#[test]
fn part_of_speech_follows_the_frame_switch() {
    let on = from_candidate(0, &candidate_with_gloss(), false, true, false);
    let joined: String = on
        .annotation
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    assert!(joined.contains("v. "), "{joined}");
    assert!(joined.contains("develop"), "{joined}");

    // 关掉后词性段消失，译词与分隔结构原样保留
    let off = from_candidate(0, &candidate_with_gloss(), false, false, false);
    let joined: String = off
        .annotation
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    assert!(!joined.contains("v. "), "{joined}");
    assert!(joined.contains("develop"), "{joined}");
    assert_eq!(on.annotation.len() - 1, off.annotation.len());
}

#[test]
fn a_gloss_without_part_of_speech_is_unchanged_by_the_switch() {
    let mut candidate = candidate_with_gloss();
    candidate.translation.as_mut().unwrap().senses_mut()[0].part_of_speech = None;
    for show_pos in [true, false] {
        let row = from_candidate(0, &candidate, false, show_pos, false);
        let joined: String = row
            .annotation
            .iter()
            .map(|(text, _)| text.as_str())
            .collect();
        assert_eq!(joined, "develop");
    }
}

/// 英文候选自己的音标排在**译文之后**：`cargo n. 货物 /ˈkɑrˌɡoʊ/`，不是 `/ˈkɑrˌɡoʊ/ n. 货物`。
#[test]
fn english_reading_goes_after_the_translation() {
    let mut candidate = candidate_with_gloss();
    candidate.text = "cargo".to_owned();
    candidate.kind = CandidateKind::English;
    candidate.reading = Some("/ˈkɑrˌɡoʊ/".to_owned());
    let row = from_candidate(0, &candidate, false, true, true);
    let joined: String = row
        .annotation
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    assert_eq!(joined, "v. develop /ˈkɑrˌɡoʊ/");
    // 音标用淡色
    let tone = row.annotation.last().map(|(_, tone)| *tone);
    assert_eq!(tone, Some(Tone::Faint));
}

/// 没有译文时音标直接跟在候选词后面，不留多余空格。
#[test]
fn english_reading_without_translation_has_no_leading_space() {
    let mut candidate = candidate_with_gloss();
    candidate.kind = CandidateKind::English;
    candidate.translation = None;
    candidate.reading = Some("/ˈkɑrˌɡoʊ/".to_owned());
    let row = from_candidate(0, &candidate, false, true, true);
    let joined: String = row
        .annotation
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    assert_eq!(joined, "/ˈkɑrˌɡoʊ/");
}

/// 关掉音标开关后，即使候选仍带着缓存的英文音标也不能掉进问字读音分支。
#[test]
fn english_reading_is_hidden_when_ipa_switch_is_off() {
    let mut candidate = candidate_with_gloss();
    candidate.text = "cargo".to_owned();
    candidate.kind = CandidateKind::English;
    candidate.reading = Some("/ˈkɑrˌɡoʊ/".to_owned());
    let row = from_candidate(0, &candidate, false, true, false);
    let joined: String = row
        .annotation
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    assert_eq!(joined, "v. develop");
}

/// 非英文候选的读音（问字模式的带调拼音）仍留在最前面。
#[test]
fn chinese_reading_stays_first() {
    let mut candidate = candidate_with_gloss();
    candidate.kind = CandidateKind::Chinese;
    candidate.reading = Some("kāi".to_owned());
    let row = from_candidate(0, &candidate, false, true, true);
    let joined: String = row
        .annotation
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    assert_eq!(joined, "kāi · v. develop");
}

#[test]
fn misreading_marks_appear_inline_and_keep_translation() {
    let mut candidate = candidate_with_gloss();
    candidate.text = "藤蔓".to_owned();
    candidate.misreading = vec![qingjian_core::CharReading {
        index: 1,
        reading: "wàn".to_owned(),
    }];
    let row = from_candidate(0, &candidate, false, true, false);
    let joined: String = row
        .annotation
        .iter()
        .map(|(text, _)| text.as_str())
        .collect();
    assert_eq!(row.text, "藤蔓(wàn)");
    assert_eq!(joined, "v. develop");
}
