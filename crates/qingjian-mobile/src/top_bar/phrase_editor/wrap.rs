//! 跨平台多行文本折行与点击定位光标（Android cosmic-text 与 iOS CoreText 均走 `char_edges`，表现 100% 一致）。

use bamboo_slip::{TextPainter, TextStyle};

/// 一条已折行的视觉行及其在全文里的字符区间与逐字边界 x（像素）。
#[derive(Debug, Clone)]
pub(crate) struct WrappedLine {
    /// 本行可见文本（不含换行符 `\n`）。
    pub(crate) text: String,
    /// 本行首字符在全文中的字符下标。
    pub(crate) char_start: usize,
    /// 本行尾字符（不含）在全文中的字符下标。
    pub(crate) char_end: usize,
    /// 本行每个字符边界相对行首的像素 x（长度为 `char_end - char_start + 1`，首项为 0）。
    pub(crate) edges: Vec<f32>,
}

/// 按 `max_width_px` 把含 `\n` 的全文折成视觉行列表（空串也会产出 1 条空行方便画光标）。
pub(crate) fn wrap_text(
    painter: &mut TextPainter,
    text: &str,
    style: &TextStyle,
    max_width_px: f32,
) -> Vec<WrappedLine> {
    let limit = max_width_px.max(16.0);
    let mut lines = Vec::new();
    let mut global_char = 0usize;

    for (para_idx, para) in text.split('\n').enumerate() {
        if para_idx > 0 {
            // 跨过前一段末尾的 '\n'
            global_char += 1;
        }
        if para.is_empty() {
            lines.push(WrappedLine {
                text: String::new(),
                char_start: global_char,
                char_end: global_char,
                edges: vec![0.0],
            });
            continue;
        }
        let chars: Vec<char> = para.chars().collect();
        let full_edges = painter.char_edges(para, style);
        let mut start = 0usize;
        while start < chars.len() {
            let base_x = full_edges.get(start).copied().unwrap_or(0.0);
            let mut end = start + 1;
            while end < chars.len() {
                let next_x = full_edges.get(end + 1).copied().unwrap_or(base_x);
                if next_x - base_x > limit {
                    break;
                }
                end += 1;
            }
            // 对纯英文单词尽量退回最近的空白处断行，避免把短单词硬拆在行尾
            if end < chars.len()
                && chars[end].is_ascii_alphanumeric()
                && let Some(ws) = (start + 1..end).rev().find(|&i| chars[i].is_whitespace())
            {
                end = ws + 1;
            }
            let slice: String = chars[start..end].iter().collect();
            let edges = if start == 0 && end == chars.len() {
                full_edges.clone()
            } else {
                painter.char_edges(&slice, style)
            };
            lines.push(WrappedLine {
                text: slice,
                char_start: global_char + start,
                char_end: global_char + end,
                edges,
            });
            start = end;
        }
        global_char += chars.len();
    }

    if lines.is_empty() {
        lines.push(WrappedLine {
            text: String::new(),
            char_start: 0,
            char_end: 0,
            edges: vec![0.0],
        });
    }
    lines
}

/// 查找光标字符下标所在的 `(行下标, 行内像素 x)`。
pub(crate) fn cursor_position(lines: &[WrappedLine], cursor_char: usize) -> (usize, f32) {
    for (idx, line) in lines.iter().enumerate() {
        let is_last = idx + 1 == lines.len();
        let next_starts_same = !is_last && lines[idx + 1].char_start == line.char_end;
        if cursor_char < line.char_end || (cursor_char == line.char_end && !next_starts_same) {
            let local = cursor_char
                .saturating_sub(line.char_start)
                .min(line.edges.len().saturating_sub(1));
            return (idx, line.edges.get(local).copied().unwrap_or(0.0));
        }
    }
    let last_idx = lines.len().saturating_sub(1);
    let last_x = lines
        .get(last_idx)
        .and_then(|l| l.edges.last().copied())
        .unwrap_or(0.0);
    (last_idx, last_x)
}

/// 根据相对正文左上角的 `(rel_x, rel_y)` 定位最近的字符下标（超过末行落到末行）。
pub(crate) fn hit_char_index(
    lines: &[WrappedLine],
    rel_x: f32,
    rel_y: f32,
    line_height_px: f32,
) -> usize {
    if lines.is_empty() {
        return 0;
    }
    let row = if rel_y <= 0.0 || line_height_px <= 0.0 {
        0
    } else {
        ((rel_y / line_height_px).floor() as usize).min(lines.len() - 1)
    };
    let line = &lines[row];
    let target_x = rel_x.max(0.0);
    let mut best_local = 0usize;
    let mut best_dist = f32::INFINITY;
    for (i, &edge_x) in line.edges.iter().enumerate() {
        let dist = (edge_x - target_x).abs();
        if dist <= best_dist {
            best_dist = dist;
            best_local = i;
        }
    }
    line.char_start + best_local
}
