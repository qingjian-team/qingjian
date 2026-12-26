//! 样例帧：主题预览图（[`crate::preview`]）、离线预览（`examples/preview.rs`）与快照测试共用。
//! 候选窗在这里；符号面板、键位提示各一个子模块。
//! 与真机上敲同样拼音看到的候选窗对照，内容要和引擎当时给的一致（人工从截图抄）。

mod keyboard;
mod panel;

pub use keyboard::{xiaohe_after_zh, xiaohe_idle};
pub use panel::panel;

use crate::{Frame, Mode, Preedit, Row, StatusCell, Tone};

/// 真机敲「nihao」看到的第一页（2026-09-13 从截图抄），拼音行带光标、译文、生词橙色、页码。
pub fn nihao() -> Frame {
    Frame {
        preedit: Some(Preedit::plain("ni'hao", 6)),
        rows: vec![
            annotated(
                0,
                "你好",
                &[
                    ("int. ", Tone::Pos),
                    ("hello", Tone::Gloss),
                    (" · ", Tone::Separator),
                    ("int. ", Tone::Pos),
                    ("hi", Tone::Gloss),
                ],
                false,
            ),
            annotated(1, "👋", &[("你好", Tone::Gloss)], false),
            annotated(2, "你好好", &[], false),
            annotated(
                3,
                "你好像",
                &[("phr. ", Tone::Pos), ("you seem", Tone::Fresh)],
                false,
            ),
            annotated(4, "你好久", &[], false),
            annotated(5, "你好看", &[], false),
            annotated(6, "你哈", &[], false),
            annotated(
                7,
                "你换",
                &[
                    ("phr. ", Tone::Pos),
                    ("you change", Tone::Fresh),
                    (" · ", Tone::Separator),
                    ("phr. ", Tone::Pos),
                    ("you swap", Tone::Fresh),
                ],
                false,
            ),
            annotated(
                8,
                "你会",
                &[("phr. ", Tone::Pos), ("you will", Tone::Fresh)],
                false,
            ),
        ],
        highlighted: Some(0),
        footer: Some("1/6".to_owned()),
        previous_page: false,
        next_page: true,
        sentence: None,
        status: None,
        mode: Mode {
            input: "中".to_owned(),
            ..Mode::default()
        },
        columns: 0,
        column_ems: Vec::new(),
        reversed: false,
        keep_annotation_line: false,
        swatch: None,
    }
}

/// 横排真机截图那一次云端整句到了：拼音行右侧带云朵的整句补全。
pub fn nihao_with_sentence() -> Frame {
    let mut frame = nihao();
    frame.sentence = Some("你好，很高兴认识你！".to_owned());
    frame
}

/// 一行候选：序号从 0 数，`annotation` 是译文各段与色调。
pub fn annotated(index: usize, text: &str, annotation: &[(&str, Tone)], cloud: bool) -> Row {
    Row {
        index: (index + 1).to_string(),
        text: text.to_owned(),
        diff: Vec::new(),
        annotation: annotation
            .iter()
            .map(|(s, tone)| ((*s).to_owned(), *tone))
            .collect(),
        cloud,
        code: None,
    }
}

/// Windows 悬浮状态条的四格，与 Server 的 `status_cells` 同序：模式、标点、符号面板、齿轮。
pub fn status_cells() -> Vec<StatusCell> {
    vec![
        StatusCell::text("中", true),
        StatusCell::text("，。", true),
        StatusCell::text("符", false),
        StatusCell::Gear,
    ]
}
