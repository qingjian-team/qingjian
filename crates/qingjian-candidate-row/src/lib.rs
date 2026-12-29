//! 候选窗口的一行：[`Candidate`] → 渲染器的 [`Row`]（序号、候选词、annotation 片段），与 macOS 端 `candidates/row.rs` 一致。
//! Windows Server 与 Linux 的 `render-ffi` 共用；Windows 的 GDI 画法也用同一个类型。

use qingjian_core::{Candidate, CandidateKind};
use qingjian_render::{Row, Tone};

/// `position` 是页内下标（从 0 起）。`show_code` 是帧下发的 `aux_code_show`（来自 `Engine::shows_candidate_code`）：
/// 打开且候选带码时，码用方括号括起来紧跟在候选词后面（`鹤[rbm]`），不进 annotation。
/// `show_pos` 是 `[general] translation_pos`：关掉时译词保留、词性段（v. / n. / adj.）不画。
/// `english_reading_ipa` 是 `[general] show_english_pronunciation`：英文候选的 `reading` 是音标
/// （`/ˈkɑrɡoʊ/`）而不是问字模式的带调拼音，用淡色画，免得跟后面同色的译文混在一起。
pub fn from_candidate(
    position: usize,
    candidate: &Candidate,
    show_code: bool,
    show_pos: bool,
    english_reading_ipa: bool,
) -> Row {
    let code = candidate
        .aux_code
        .as_ref()
        .filter(|_| show_code)
        .map(|code| format!("[{code}]"));
    let mut annotation = Vec::new();
    // 英文候选的 reading 是音标（辅助信息，排到译文之后、淡色）；其余候选的 reading 是问字模式
    // 答案的带调拼音，那是候选本身的内容，留在最前面、用译词色。
    let english_ipa = candidate
        .reading
        .as_ref()
        .filter(|_| english_reading_ipa && candidate.kind == CandidateKind::English)
        .cloned();
    if let Some(reading) = candidate
        .reading
        .as_ref()
        .filter(|_| candidate.kind != CandidateKind::English)
    {
        annotation.push((reading.clone(), Tone::Gloss));
    }
    if let Some(translation) = &candidate.translation {
        for (i, sense) in translation.senses().iter().enumerate() {
            if i > 0 || !annotation.is_empty() {
                annotation.push((" · ".to_owned(), Tone::Separator));
            }
            if show_pos && let Some(pos) = sense.part_of_speech {
                annotation.push((format!("{pos} "), Tone::Pos));
            }
            let tone = if sense.fresh {
                Tone::Fresh
            } else {
                Tone::Gloss
            };
            for segment in sense.furigana() {
                annotation.push((segment.text, tone));
                if let Some(reading) = segment.reading {
                    annotation.push((format!("({reading})"), Tone::Faint));
                }
            }
            // 译文的音标跟在译词后面、不带括号（`hello /həˈloʊ/`）；括号是日语假名的写法
            if let Some(pronunciation) = &sense.pronunciation {
                annotation.push((format!(" {pronunciation}"), Tone::Faint));
            }
        }
    }
    if let Some(comment) = candidate.comment.as_ref() {
        if !annotation.is_empty() {
            annotation.push((" · ".to_owned(), Tone::Separator));
        }
        annotation.push((comment.clone(), Tone::Gloss));
    }
    // 英文候选自己的音标也排在译文之后，前面补一个空格与译文分开
    if let Some(reading) = english_ipa {
        if !annotation.is_empty() {
            annotation.push((" ".to_owned(), Tone::Separator));
        }
        annotation.push((reading, Tone::Faint));
    }
    Row {
        index: qingjian_platform::slot_label(position),
        text: candidate.display_text().into_owned(),
        diff: Vec::new(),
        code,
        annotation,
        cloud: candidate.kind == CandidateKind::Cloud,
    }
}

#[cfg(test)]
mod tests;
