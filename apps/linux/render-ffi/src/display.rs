//! Linux Server 帧到共享渲染模型的转换，不排序候选或改写上屏文本。
use qingjian_platform::LayoutMode;
use qingjian_platform::protocol::{Frame as ProtocolFrame, PreeditKind};
use qingjian_render::{Frame, Mode, Preedit, PreeditSegment, PreeditStyle, Row};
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
            if let Some(translation) = &candidate.translation {
                let shown = translation.senses().iter().enumerate();
                senses.extend(
                    shown
                        .filter(|(_, sense)| !sense.text.is_empty())
                        .map(|(sense, _)| Exposure { row: index, sense }),
                );
            }
            qingjian_candidate_row::from_candidate(
                index,
                candidate,
                source.aux_code_show,
                source.translation_pos,
                source.english_reading_ipa,
            )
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
        // 协议里 usize::MAX 表示不高亮
        highlighted: (source.highlight != usize::MAX).then_some(source.highlight),
        columns: source.columns,
        column_ems: source.column_ems.clone(),
        footer: (source.page_count > 1)
            .then(|| format!("{}/{}", source.page + 1, source.page_count)),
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
