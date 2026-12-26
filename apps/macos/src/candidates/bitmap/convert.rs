//! 壳的帧类型 → 渲染器的帧类型。两边字段一一对应，spike 定型后壳直接用渲染器的类型，这层就没了。

use crate::candidates::frame::Frame;
use crate::candidates::preedit::{Preedit, PreeditStyle};
use crate::candidates::row::{Row, Tone};

pub(super) fn frame(frame: &Frame) -> qingjian_render::Frame {
    qingjian_render::Frame {
        preedit: frame.preedit.as_ref().map(preedit),
        rows: frame.rows.iter().map(row).collect(),
        highlighted: Some(frame.highlighted),
        columns: frame.columns,
        column_ems: frame.column_ems.clone(),
        footer: frame.footer.clone(),
        previous_page: frame.pages_around.0,
        next_page: frame.pages_around.1,
        sentence: frame.sentence.clone(),
        status: frame.status.clone(),
        mode: frame.mode.clone(),
        reversed: frame.reversed,
        keep_annotation_line: frame.keep_annotation_line,
        swatch: None,
    }
}

fn preedit(preedit: &Preedit) -> qingjian_render::Preedit {
    qingjian_render::Preedit {
        segments: preedit
            .segments
            .iter()
            .map(|segment| qingjian_render::PreeditSegment {
                text: segment.text.clone(),
                style: match segment.style {
                    PreeditStyle::Typed => qingjian_render::PreeditStyle::Typed,
                    PreeditStyle::Rest => qingjian_render::PreeditStyle::Rest,
                    PreeditStyle::Struck => qingjian_render::PreeditStyle::Struck,
                },
            })
            .collect(),
        cursor: preedit.cursor,
    }
}

fn row(row: &Row) -> qingjian_render::Row {
    qingjian_render::Row {
        index: row.index.clone(),
        text: row.text.clone(),
        diff: row.diff.clone(),
        code: row.code.clone(),
        annotation: row
            .annotation
            .iter()
            .map(|(text, tone)| {
                let tone = match tone {
                    Tone::Gloss => qingjian_render::Tone::Gloss,
                    Tone::Fresh => qingjian_render::Tone::Fresh,
                    Tone::Faint => qingjian_render::Tone::Faint,
                    Tone::Pos => qingjian_render::Tone::Pos,
                    Tone::Separator => qingjian_render::Tone::Separator,
                };
                (text.clone(), tone)
            })
            .collect(),
        cloud: row.cloud,
    }
}
