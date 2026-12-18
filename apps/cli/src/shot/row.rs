//! 候选 → 渲染器的一行，按缺省配置（显示词性、不显示辅码与音标）走 Windows Server `ui/candidates/row.rs` 的规则。

use qingjian_core::{Candidate, CandidateKind};
use qingjian_render::{Row, Tone};

/// `position` 是页内下标（从 0 起）。
pub fn from_candidate(position: usize, candidate: &Candidate) -> Row {
    let mut annotation = Vec::new();
    // 问字模式答案的带调拼音是候选本身的内容，排在最前面；英文候选的 reading 是音标，缺省不画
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
            if let Some(pos) = sense.part_of_speech {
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
        }
    }
    if let Some(comment) = candidate.comment.as_ref() {
        if !annotation.is_empty() {
            annotation.push((" · ".to_owned(), Tone::Separator));
        }
        annotation.push((comment.clone(), Tone::Gloss));
    }
    Row {
        index: (position + 1).to_string(),
        text: candidate.text.clone(),
        diff: Vec::new(),
        code: None,
        annotation,
        cloud: candidate.kind == CandidateKind::Cloud,
    }
}
