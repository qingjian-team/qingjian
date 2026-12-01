//! 候选窗一帧的内容：渲染器的 [`Frame`] 换成写进 JSON 的样子，样式与色调用小写字符串。

mod row;

use qingjian_render::{Frame, PreeditStyle, Tone};

pub use row::WindowRow;

/// 候选窗一帧的内容，字段与 [`Frame`] 对应。
#[derive(serde::Serialize)]
pub struct Window {
    /// 拼音行各段：文字与样式（typed / rest / struck / aux_code / pinned）。
    pub preedit: Vec<(String, &'static str)>,

    /// 拼音行里光标的字符位置。
    pub preedit_cursor: usize,

    /// 候选行。
    pub rows: Vec<WindowRow>,

    /// 高亮行。
    pub highlighted: Option<usize>,

    /// 页码。
    pub footer: Option<String>,

    /// 往前还有页。
    pub previous_page: bool,

    /// 往后还有页。
    pub next_page: bool,
}

impl From<&Frame> for Window {
    fn from(frame: &Frame) -> Self {
        Self {
            preedit: frame
                .preedit
                .iter()
                .flat_map(|preedit| &preedit.segments)
                .map(|segment| (segment.text.clone(), style_name(segment.style)))
                .collect(),
            preedit_cursor: frame.preedit.as_ref().map_or(0, |preedit| preedit.cursor),
            rows: frame
                .rows
                .iter()
                .map(|row| WindowRow {
                    index: row.index.clone(),
                    text: row.text.clone(),
                    annotation: row
                        .annotation
                        .iter()
                        .map(|(text, tone)| (text.clone(), tone_name(*tone)))
                        .collect(),
                    cloud: row.cloud,
                })
                .collect(),
            highlighted: frame.highlighted,
            footer: frame.footer.clone(),
            previous_page: frame.previous_page,
            next_page: frame.next_page,
        }
    }
}

fn style_name(style: PreeditStyle) -> &'static str {
    match style {
        PreeditStyle::Typed => "typed",
        PreeditStyle::Rest => "rest",
        PreeditStyle::Struck => "struck",
        PreeditStyle::AuxCode => "aux_code",
        PreeditStyle::Pinned => "pinned",
    }
}

fn tone_name(tone: Tone) -> &'static str {
    match tone {
        Tone::Gloss => "gloss",
        Tone::Fresh => "fresh",
        Tone::Faint => "faint",
        Tone::Pos => "pos",
        Tone::Separator => "separator",
        Tone::Code => "code",
    }
}
