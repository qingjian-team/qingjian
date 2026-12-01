//! 候选条：把帧里的候选换成渲染器的行，画成位图交给壳贴（见 `docs/design/rendering.md`）。

mod hit;
mod meta;
mod painter;

use qingjian_core::candidate::furigana;
use qingjian_render::{Preedit, PreeditSegment, PreeditStyle, Row, Tone};

use crate::frame::{Frame, FrameCandidate};

pub use self::hit::StripHit;
pub use self::meta::StripMeta;
pub use self::painter::StripPainter;

/// 译文一行最宽（点），超出的截断加省略号；与主题里候选条的译文字号一起定。
const MAX_GLOSS_WIDTH: f32 = 120.0;

/// 候选条译文的字号（点），与主题 `strip_cell` 里的一致，截断时量宽度用。
const GLOSS_SIZE: f32 = 11.5;

/// 每个候选只带第一条译文（词性 + 释义），长的截断；更多的译文在长按气泡里。`text_scale` 是设置里的字号档，宽度与字号一起放大。
/// 日文译词同桌面候选窗按汉字段注假名（`開発(かいはつ)する`），假名淡色：汉字写法与中文相同的（`床前明月光`）不注就看不出是日语。
fn rows(
    candidates: &[FrameCandidate],
    text_scale: f32,
    mut measure: impl FnMut(&str, f32) -> f32,
) -> Vec<Row> {
    let (room, size) = (MAX_GLOSS_WIDTH * text_scale, GLOSS_SIZE * text_scale);
    candidates
        .iter()
        .enumerate()
        .map(|(i, candidate)| {
            // emoji 由壳在词的位置上画，这里只占位：系统字体画得出彩色 emoji 时两份会叠成重影（#902）
            let emoji = has_emoji(&candidate.text);
            let text = if emoji {
                emoji_placeholder(&candidate.text)
            } else {
                candidate.text.clone()
            };
            let mut row = Row::plain(i, text);
            if !emoji {
                row.diff = candidate.diff.clone();
            }
            row.index.clear();
            row.cloud = candidate.cloud;
            if let Some(sense) = candidate.senses.first() {
                let pos = sense.pos.map(|pos| format!("{pos} ")).unwrap_or_default();
                let room = room - measure(&pos, size);
                if !pos.is_empty() {
                    row.annotation.push((pos, Tone::Pos));
                }
                let tone = if sense.fresh {
                    Tone::Fresh
                } else {
                    Tone::Gloss
                };
                let parts = match &sense.reading {
                    Some(reading) => furigana(&sense.text, reading)
                        .into_iter()
                        .flat_map(|segment| {
                            let reading = segment.reading.map(|r| (format!("({r})"), Tone::Faint));
                            std::iter::once((segment.text, tone)).chain(reading)
                        })
                        .collect(),
                    None => vec![(sense.text.clone(), tone)],
                };
                row.annotation
                    .extend(fit_parts(parts, room, |text| measure(text, size)));
            }
            row
        })
        .collect()
}

/// 拼音行：九宫格选定的那几个字（[`Frame::preedit_pinned`]）一段画下划线，前后照常。
fn preedit(frame: &Frame) -> Preedit {
    let chars: Vec<char> = frame.preedit.chars().collect();
    let end = frame.preedit_pinned.1.min(chars.len());
    let start = frame.preedit_pinned.0.min(end);
    let segments = [
        (0, start, PreeditStyle::Typed),
        (start, end, PreeditStyle::Pinned),
        (end, chars.len(), PreeditStyle::Typed),
    ]
    .into_iter()
    .filter(|(from, to, _)| from < to)
    .map(|(from, to, style)| PreeditSegment {
        text: chars[from..to].iter().collect(),
        style,
    })
    .collect();
    Preedit {
        segments,
        cursor: frame.preedit_cursor,
    }
}

/// 几段连着放进 `room` 点宽：整条放得下原样返回；放不下就先给「…」留出宽度，按字往里填，「…」接在最后一段留下的字后面。
fn fit_parts(
    parts: Vec<(String, Tone)>,
    room: f32,
    mut width: impl FnMut(&str) -> f32,
) -> Vec<(String, Tone)> {
    let whole: String = parts.iter().map(|(text, _)| text.as_str()).collect();
    if width(&whole) <= room {
        return parts;
    }
    let budget = room - width("…");
    let mut kept: Vec<(String, Tone)> = Vec::new();
    let mut taken = String::new();
    'parts: for (text, tone) in parts {
        let mut piece = String::new();
        for c in text.chars() {
            taken.push(c);
            if width(&taken) > budget {
                if !piece.is_empty() {
                    kept.push((piece, tone));
                }
                break 'parts;
            }
            piece.push(c);
        }
        kept.push((piece, tone));
    }
    match kept.last_mut() {
        Some((last, _)) => last.push('…'),
        None => kept.push(("…".to_owned(), Tone::Gloss)),
    }
    kept
}

/// 文本里有没有要按彩色 emoji 画的字：象形符号区、杂项技术符号（⌚⌛⏰ 这些默认就是 emoji，不带 FE0F）、
/// 杂项符号、变体选择符 U+FE0F。
fn has_emoji(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(c as u32,
            0x1F000..=0x1FAFF | 0x2300..=0x23FF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0xFE0F)
    })
}

/// emoji 候选的占位：每个看得见的 emoji 一个全角空格，与壳画的 emoji 差不多宽。
/// 连接符、变体选择符、肤色、标签与键帽组合符不占位，国旗的两个区域指示符算一个。
fn emoji_placeholder(text: &str) -> String {
    let mut regional = 0;
    let count = text
        .chars()
        .filter(|&c| match c as u32 {
            0x200D | 0xFE0E | 0xFE0F | 0x20E3 | 0x1F3FB..=0x1F3FF | 0xE0020..=0xE007F => false,
            0x1F1E6..=0x1F1FF => {
                regional += 1;
                regional % 2 == 1
            }
            _ => true,
        })
        .count();
    "\u{3000}".repeat(count.max(1))
}

#[cfg(test)]
mod tests;
