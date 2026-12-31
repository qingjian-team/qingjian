//! 画一帧用到的小工具：量字、截尾、落笔、填色，以及几处由主题与行数据推出来的宽度。

use windows::Win32::Foundation::{COLORREF, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateRoundRectRgn, CreateSolidBrush, DeleteObject, FillRect, FillRgn,
    GGI_MARK_NONEXISTING_GLYPHS, GetGlyphIndicesW, GetTextExtentPoint32W, GetTextMetricsW, HDC,
    HFONT, SelectObject, SetTextColor, TEXTMETRICW, TextOutW,
};
use windows::core::PCWSTR;

use qingjian_platform::protocol::PreeditKind;

use super::{CLOUD_GLYPH, Columns};
use crate::com::candidates::paint::row::{Row, Tone};
use crate::com::candidates::paint::theme::Theme;

/// 超宽候选截尾补的省略号。
const ELLIPSIS: &str = "…";

/// 信息行里画一段小字，宽度超过 `budget` 就截断；返回画了多宽。
pub(super) fn draw_clipped(
    hdc: HDC,
    theme: &Theme,
    text: &str,
    color: COLORREF,
    x: i32,
    y: i32,
    budget: i32,
) -> i32 {
    let (shown, _) = truncate(hdc, theme.small_font, text, budget.max(0) as f32);
    draw_text(hdc, theme.small_font, color, x, y, &shown)
}

/// `text` 宽度超过 `max_width` 就从末尾去字、补上「…」直到放得下；返回显示文字与是否截断过。
pub(super) fn truncate(hdc: HDC, font: HFONT, text: &str, max_width: f32) -> (String, bool) {
    if text.is_empty() || measure(hdc, font, text).cx as f32 <= max_width {
        return (text.to_owned(), false);
    }
    let kept: Vec<char> = text.chars().collect();
    for n in (0..kept.len()).rev() {
        let mut candidate: String = kept[..n].iter().collect();
        candidate.push_str(ELLIPSIS);
        if n == 0 || measure(hdc, font, &candidate).cx as f32 <= max_width {
            return (candidate, true);
        }
    }
    (ELLIPSIS.to_owned(), true)
}

/// 按字数估一段文字几个候选字宽（宽字符一个，拉丁字母、数字不到一个）。
pub(super) fn estimated_ems(text: &str) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { 0.62 } else { 1.0 })
        .sum()
}

pub(super) fn columns(hdc: HDC, theme: &Theme, rows: &[Row]) -> Columns {
    let mut columns = Columns {
        index_width: 0,
        text_width: 0,
        annotation_width: 0,
        row_height: 0,
    };
    for row in rows {
        let index = measure(hdc, theme.index_font, &row.index);
        let text = measure(hdc, theme.text_font, &row.text);
        let annotation: i32 = row
            .annotation
            .iter()
            .map(|seg| gloss_width(hdc, theme, &seg.text))
            .sum();
        columns.index_width = columns.index_width.max(index.cx);
        columns.text_width = columns
            .text_width
            .max(text.cx + cloud_prefix_width(hdc, theme, row) + code_width(hdc, theme, row));
        columns.annotation_width = columns.annotation_width.max(annotation);
    }
    columns.row_height = row_text_height(hdc, theme) + theme.row_padding * 2;
    columns
}

/// 一行候选里最高的那种字的高度；几种字号各自能调，行高按它留。
pub(super) fn row_text_height(hdc: HDC, theme: &Theme) -> i32 {
    [theme.text_font, theme.small_font, theme.index_font]
        .into_iter()
        .map(|font| line_height(hdc, font))
        .max()
        .unwrap_or(0)
}

/// 候选词在一行里往下挪多少才纵向居中；候选词是最高的字时为 0。
pub(super) fn text_offset(hdc: HDC, theme: &Theme) -> i32 {
    (row_text_height(hdc, theme) - line_height(hdc, theme.text_font)) / 2
}

/// 小字相对候选词往下挪多少才纵向居中；小字更高时是负的。
pub(super) fn small_offset(hdc: HDC, theme: &Theme, text_height: i32) -> i32 {
    (text_height - line_height(hdc, theme.small_font)) / 2
}

/// 序号相对候选词往下挪多少：平时与小字同一顶边；小字比候选词高、或序号比小字高时自己居中。
pub(super) fn index_offset(hdc: HDC, theme: &Theme, text_height: i32) -> i32 {
    let small = small_offset(hdc, theme, text_height);
    let centered = (text_height - line_height(hdc, theme.index_font)) / 2;
    if small < 0 {
        centered
    } else {
        small.min(centered)
    }
}

/// 云朵字形加它与后面文字的间隔。
pub(super) fn cloud_glyph_width(hdc: HDC, theme: &Theme) -> i32 {
    measure(hdc, theme.small_font, CLOUD_GLYPH).cx + theme.column_gap / 2
}

pub(super) fn cloud_prefix_width(hdc: HDC, theme: &Theme, row: &Row) -> i32 {
    if row.cloud {
        cloud_glyph_width(hdc, theme)
    } else {
        0
    }
}

/// 候选词后面那段辅码的宽度；没有码是 0。
pub(super) fn code_width(hdc: HDC, theme: &Theme, row: &Row) -> i32 {
    row.code
        .as_ref()
        .map_or(0, |code| measure(hdc, theme.small_font, code).cx)
}

/// 画候选词本体，云端词前带小云朵、后面紧跟辅码。返回占用宽度。
pub(super) fn draw_word(
    hdc: HDC,
    theme: &Theme,
    row: &Row,
    x: i32,
    baseline: i32,
    small_offset: i32,
    highlighted: bool,
) -> i32 {
    let prefix = cloud_prefix_width(hdc, theme, row);
    let color = if row.cloud {
        draw_text(
            hdc,
            theme.small_font,
            theme.cloud(highlighted),
            x,
            baseline + small_offset,
            CLOUD_GLYPH,
        );
        theme.cloud(highlighted)
    } else {
        theme.text(highlighted)
    };
    let mut width =
        prefix + draw_text(hdc, theme.text_font, color, x + prefix, baseline, &row.text);
    if let Some(code) = &row.code {
        width += draw_text(
            hdc,
            theme.small_font,
            tone_color(theme, Tone::Code, highlighted),
            x + width,
            baseline + small_offset,
            code,
        );
    }
    width
}

pub(super) fn tone_color(theme: &Theme, tone: Tone, highlighted: bool) -> COLORREF {
    match tone {
        Tone::Gloss => theme.gloss(highlighted),
        Tone::Fresh => theme.fresh(highlighted),
        Tone::Faint | Tone::Pos => theme.pos(highlighted),
        Tone::Code => theme.gloss(highlighted),
    }
}

/// 一行的注记按「第几条译词」切开：返回 (译词序号, 相对注记起点的偏移, 宽度)。
/// 点译文上屏那一条时用；分隔符不属于任何一条。
pub(super) fn sense_spans(hdc: HDC, theme: &Theme, row: &Row) -> Vec<(usize, i32, i32)> {
    let mut spans: Vec<(usize, i32, i32)> = Vec::new();
    let mut x = 0;
    for seg in &row.annotation {
        let width = gloss_width(hdc, theme, &seg.text);
        if let Some(sense) = seg.sense {
            match spans.last_mut() {
                Some((last, _, span)) if *last == sense => *span += width,
                _ => spans.push((sense, x, width)),
            }
        }
        x += width;
    }
    spans
}

/// 译文这一段用的字体：第一个字都全的，都缺字时用最后那个内置字体（GDI 不替用户选的字体补字，音标会画成方框）。
pub(super) fn gloss_font(hdc: HDC, theme: &Theme, text: &str) -> HFONT {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let fonts = &theme.annotation_fonts;
    fonts
        .iter()
        .copied()
        .find(|font| has_glyphs(hdc, *font, &utf16))
        .or(fonts.last().copied())
        .unwrap_or(theme.small_font)
}

/// `font` 有没有 `text` 里的全部字形；问不出来当有。
fn has_glyphs(hdc: HDC, font: HFONT, text: &[u16]) -> bool {
    let mut glyphs = vec![0u16; text.len()];
    let found = unsafe {
        SelectObject(hdc, font.into());
        GetGlyphIndicesW(
            hdc,
            PCWSTR(text.as_ptr()),
            text.len() as i32,
            glyphs.as_mut_ptr(),
            GGI_MARK_NONEXISTING_GLYPHS,
        )
    };
    found == u32::MAX || !glyphs.contains(&u16::MAX)
}

pub(super) fn gloss_width(hdc: HDC, theme: &Theme, text: &str) -> i32 {
    let font = gloss_font(hdc, theme, text);
    measure(hdc, font, text).cx
}

/// 画一段译文，`y` 是小字行的顶边；几种字体的底线对到小字那条上。返回宽度。
pub(super) fn draw_gloss(
    hdc: HDC,
    theme: &Theme,
    color: COLORREF,
    x: i32,
    y: i32,
    text: &str,
) -> i32 {
    let font = gloss_font(hdc, theme, text);
    let shift = ascent(hdc, theme.small_font) - ascent(hdc, font);
    draw_text(hdc, font, color, x, y + shift, text)
}

pub(super) fn ascent(hdc: HDC, font: HFONT) -> i32 {
    let mut metrics = TEXTMETRICW::default();
    unsafe {
        SelectObject(hdc, font.into());
        let _ = GetTextMetricsW(hdc, &mut metrics);
    }
    metrics.tmAscent
}

/// 拼音行光标前 `cursor` 个字符。
pub(super) fn concat_before_cursor(preedit: &[(String, PreeditKind)], cursor: usize) -> String {
    preedit
        .iter()
        .flat_map(|(text, _)| text.chars())
        .take(cursor)
        .collect()
}

/// 画一段文字，`(x, y)` 是左上角，返回宽度。调用方先 `SetBkMode(TRANSPARENT)`。
pub(super) fn draw_text(hdc: HDC, font: HFONT, color: COLORREF, x: i32, y: i32, text: &str) -> i32 {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    unsafe {
        SelectObject(hdc, font.into());
        SetTextColor(hdc, color);
        let _ = TextOutW(hdc, x, y, &utf16);
        let _ = GetTextExtentPoint32W(hdc, &utf16, &mut size);
    }
    size.cx
}

pub(super) fn measure(hdc: HDC, font: HFONT, text: &str) -> SIZE {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE::default();
    unsafe {
        SelectObject(hdc, font.into());
        let _ = GetTextExtentPoint32W(hdc, &utf16, &mut size);
    }
    size
}

pub(super) fn line_height(hdc: HDC, font: HFONT) -> i32 {
    measure(hdc, font, "x").cy
}

/// 细线 / 光标的粗细，随 DPI 放大。
pub(super) fn scale_line(theme: &Theme) -> i32 {
    (theme.padding / 8).max(1)
}

pub(super) fn fill_rect(hdc: HDC, rect: RECT, color: COLORREF) {
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(hdc, &rect, brush);
        let _ = DeleteObject(brush.into());
    }
}

pub(super) fn fill_round_rect(hdc: HDC, rect: RECT, color: COLORREF, radius: i32) {
    let diameter = (radius * 2).max(1);
    unsafe {
        let region = CreateRoundRectRgn(
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            diameter,
            diameter,
        );
        let brush = CreateSolidBrush(color);
        let _ = FillRgn(hdc, region, brush);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(region.into());
    }
}
