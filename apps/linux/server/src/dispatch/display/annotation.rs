//! Linux 面板的显示注释；原始候选与译文保持不变，上屏只提交原文。
use qingjian_core::Sense;
use qingjian_platform::protocol::Frame;
use serde_json::{Value, json};

/// 给候选补上插件直接照着画的文字：错音候选的 `display`（`藤蔓(wàn)`）与各条释义的 `annotation`。
pub(super) fn annotate_frame(frame: &Frame, value: &mut Value) {
    let Some(items) = value["candidates"]["items"].as_array_mut() else {
        return;
    };
    for (candidate, item) in frame.candidates.items.iter().zip(items) {
        if candidate.is_misreading() {
            item["display"] = json!(candidate.display_text());
        }
        let Some(translation) = &candidate.translation else {
            continue;
        };
        for (index, sense) in translation.senses().iter().enumerate() {
            item["translation"]["senses"][index]["annotation"] =
                json!(annotation(sense, frame.translation_pos));
        }
    }
}

fn annotation(sense: &Sense, part_of_speech: bool) -> String {
    if sense.text.is_empty() {
        return String::new();
    }
    let mut text = String::new();
    if let Some(pos) = sense.part_of_speech.filter(|_| part_of_speech) {
        text.push_str(pos.abbreviation());
        text.push(' ');
    }
    for segment in sense.furigana() {
        text.push_str(&segment.text);
        if let Some(reading) = segment.reading {
            text.push('(');
            text.push_str(&reading);
            text.push(')');
        }
    }
    text
}
