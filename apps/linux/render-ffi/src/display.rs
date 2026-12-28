//! Linux Server 帧到共享渲染模型的转换，不排序候选或改写上屏文本。
use qingjian_core::CandidateKind;
use qingjian_platform::LayoutMode;
use qingjian_platform::protocol::{Frame as ProtocolFrame, PreeditKind};
use qingjian_render::{Frame, Mode, Preedit, PreeditSegment, PreeditStyle, Row, Tone};
use serde_json::Value;

use crate::exposure::Exposure;

pub(crate) struct DisplayFrame {
    pub(crate) frame: Frame,

    pub(crate) senses: Vec<Exposure>,

    pub(crate) style: Value,

    pub(crate) theme_id: String,
}

pub(crate) fn from_protocol(source: &ProtocolFrame, raw: &Value) -> DisplayFrame {
    let mut senses = Vec::new();
    let rows = source
        .candidates
        .items
        .iter()
        .enumerate()
        .map(|(index, candidate)| {
            if candidate.text.is_empty() {
                return Row::default();
            }
            let mut row = Row::plain(index, candidate_display(raw, index, &candidate.text));
            if index == 9 {
                row.index = "0".into();
            }
            if raw
                .get("display")
                .and_then(|style| style.get("candidate_diff_highlight"))
                .and_then(Value::as_bool)
                .unwrap_or(true)
            {
                row.diff = source.differs.get(index).cloned().unwrap_or_default();
            }
            row.cloud = candidate.kind == CandidateKind::Cloud;
            if source.aux_code_show {
                row.code = candidate.aux_code.clone();
            }
            if source.english_reading_ipa
                && let Some(reading) = &candidate.reading
            {
                row.annotation.push((reading.clone(), Tone::Gloss));
            }
            if let Some(translation) = &candidate.translation {
                for (sense_index, sense) in translation.senses().iter().enumerate() {
                    if !row.annotation.is_empty() {
                        row.annotation.push((" · ".to_owned(), Tone::Faint));
                    }
                    let start = row.annotation.len();
                    if source.translation_pos
                        && let Some(pos) = sense.part_of_speech
                    {
                        row.annotation
                            .push((format!("{} ", pos.abbreviation()), Tone::Faint));
                    }
                    let tone = if sense.fresh {
                        Tone::Fresh
                    } else {
                        Tone::Gloss
                    };
                    for segment in sense.furigana() {
                        if !segment.text.is_empty() {
                            row.annotation.push((segment.text, tone));
                        }
                        if let Some(reading) = segment.reading {
                            row.annotation.push((format!("({reading})"), Tone::Faint));
                        }
                    }
                    if let Some(pronunciation) = &sense.pronunciation {
                        row.annotation
                            .push((format!(" {pronunciation}"), Tone::Faint));
                    }
                    if !sense.text.is_empty() {
                        senses.push(Exposure {
                            row: index,
                            sense: sense_index,
                        });
                    }
                    if row.annotation.len() == start && !sense.text.is_empty() {
                        row.annotation.push((sense.text.clone(), tone));
                    }
                }
            }
            if let Some(comment) = &candidate.comment {
                if !row.annotation.is_empty() {
                    row.annotation.push((" · ".to_owned(), Tone::Faint));
                }
                row.annotation.push((comment.clone(), Tone::Faint));
            }
            row
        })
        .collect();
    let (segments, cursor) = source
        .window_preedit
        .as_deref()
        .map(|(segments, cursor)| (segments.as_slice(), *cursor))
        .unwrap_or((&source.preedit, source.cursor));
    let preedit = (!segments.is_empty()).then(|| Preedit {
        segments: segments
            .iter()
            .map(|segment| PreeditSegment {
                text: segment.text.clone(),
                style: match segment.kind {
                    PreeditKind::Typed => PreeditStyle::Typed,
                    PreeditKind::Rest => PreeditStyle::Rest,
                    PreeditKind::Corrected => PreeditStyle::Struck,
                    PreeditKind::AuxCode => PreeditStyle::AuxCode,
                },
            })
            .collect(),
        cursor,
    });
    let mode = raw.get("mode");
    let frame = Frame {
        preedit,
        rows,
        highlighted: Some(source.highlight),
        columns: source.columns,
        column_ems: source.column_ems.clone(),
        footer: Some(format!("{}/{}", source.page + 1, source.page_count.max(1))),
        previous_page: source.page > 0,
        next_page: source.page + 1 < source.page_count,
        sentence: source.sentence.clone(),
        status: source.notice.clone(),
        mode: Mode {
            english: mode
                .and_then(|value| value.get("english"))
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            input: mode
                .and_then(|value| value.get("input"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            traditional: mode
                .and_then(|value| value.get("traditional"))
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            full_width: mode
                .and_then(|value| value.get("full_width"))
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            scheme: mode
                .and_then(|value| value.get("scheme"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            locale: mode
                .and_then(|value| value.get("locale"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        },
        reversed: false,
        keep_annotation_line: source.layout == LayoutMode::Horizontal,
    };
    let mut style = raw.get("display").cloned().unwrap_or_default();
    if !style.is_object() {
        style = serde_json::json!({});
    }
    let theme_id = raw
        .get("theme_id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .unwrap_or("qingjian")
        .to_owned();
    DisplayFrame {
        frame,
        senses,
        style,
        theme_id,
    }
}

fn candidate_display(raw: &Value, index: usize, text: &str) -> String {
    raw.get("candidates")
        .and_then(|candidates| candidates.get("items"))
        .and_then(Value::as_array)
        .and_then(|items| items.get(index))
        .and_then(|item| item.get("display"))
        .and_then(Value::as_str)
        .unwrap_or(text)
        .to_owned()
}
