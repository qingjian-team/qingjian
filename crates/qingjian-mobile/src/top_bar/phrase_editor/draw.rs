//! 常用语 / 剪贴板内联编辑条自绘渲染（视觉与 Android `PhraseEditor.kt` 像素对齐，遵循 `MobilePalette`）。

use bamboo_slip::{Canvas, Color, FontWeight, TextPainter};

use crate::layout::KeyboardLayout;
use crate::panel::chrome::text_style;
use crate::surface::icons::{PanelIcon, draw_panel_icon};
use crate::theme::MobilePalette;
use crate::top_bar::phrase_editor::wrap::{cursor_position, wrap_text};
use crate::top_bar::phrase_editor::{EditorField, PhraseEditorState, TEXT_PADDING_PT, TITLE_PT};

/// 常用语编辑条各子区域的像素几何（绘制与触摸命中、无障碍节点共用）。
#[derive(Debug, Clone, Copy)]
pub(crate) struct PhraseEditorGeom {
    pub(crate) width: f32,
    pub(crate) height: f32,
    pub(crate) title_h: f32,
    pub(crate) fields_h: f32,
    pub(crate) pad: f32,
    pub(crate) box_left: f32,
    pub(crate) box_top: f32,
    pub(crate) box_right: f32,
    pub(crate) box_bottom: f32,
    pub(crate) text_bottom: f32,
    pub(crate) text_left: f32,
    pub(crate) text_top: f32,
    pub(crate) text_width: f32,
    pub(crate) text_clip_bottom: f32,
}

impl PhraseEditorGeom {
    pub(crate) fn compute(layout: &KeyboardLayout, state: &PhraseEditorState) -> Self {
        let scale = layout.scale;
        let width = layout.width_px as f32;
        let height = layout.top_bar_height_px;
        let title_h = TITLE_PT * scale;
        let fields_h = state.fields_pt() * scale;
        let pad = TEXT_PADDING_PT * scale;
        let box_left = 10.0 * scale;
        let box_top = title_h;
        let box_right = (width - 10.0 * scale).max(box_left + 1.0);
        let box_bottom = (height - 6.0 * scale).max(box_top + 1.0);
        let text_bottom = (box_bottom - fields_h).max(box_top + 1.0);
        let text_left = box_left + pad;
        let text_top = box_top + pad;
        let text_width = (box_right - box_left - pad * 2.0).max(16.0);
        let text_clip_bottom = (text_bottom - 18.0 * scale).max(text_top + 1.0);
        Self {
            width,
            height,
            title_h,
            fields_h,
            pad,
            box_left,
            box_top,
            box_right,
            box_bottom,
            text_bottom,
            text_left,
            text_top,
            text_width,
            text_clip_bottom,
        }
    }

    pub(crate) fn box_center_x(&self) -> f32 {
        (self.box_left + self.box_right) * 0.5
    }
}

/// 渲染常用语 / 剪贴板编辑条，并返回更新后的正文滚动偏移。
pub(crate) fn draw_phrase_editor(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    layout: &KeyboardLayout,
    palette: &MobilePalette,
    state: &PhraseEditorState,
    composing: &str,
    composing_cursor: usize,
) -> f32 {
    let scale = layout.scale;
    let geom = PhraseEditorGeom::compute(layout, state);
    if geom.height <= 0.0 || geom.width <= 0.0 {
        return state.text_scroll_px;
    }

    // 整块顶栏底板色
    canvas.fill_rect(0.0, 0.0, geom.width, geom.height, palette.board);

    // 顶部标题栏：左 ⌄ 收起、中品牌色标题、右「完成」
    let top_cy = geom.title_h * 0.5;
    draw_panel_icon(
        canvas,
        PanelIcon::Expand,
        28.0 * scale,
        top_cy,
        22.0 * scale,
        palette.text,
    );
    let title_style = text_style(
        16.5,
        scale,
        FontWeight(600),
        palette.brand,
        palette.text_gamma,
    );
    let title = state.title();
    let title_sz = painter.measure(title, &title_style);
    painter.draw(
        canvas,
        title,
        &title_style,
        geom.width * 0.5 - title_sz.width * 0.5,
        top_cy - title_sz.height * 0.5,
    );

    let done_style = text_style(
        15.5,
        scale,
        FontWeight(600),
        palette.text,
        palette.text_gamma,
    );
    let done_sz = painter.measure("完成", &done_style);
    painter.draw(
        canvas,
        "完成",
        &done_style,
        geom.width - 34.0 * scale - done_sz.width * 0.5,
        top_cy - done_sz.height * 0.5,
    );

    // 主圆角卡片（palette.key 对应 Android 的 palette.surface）
    canvas.fill_round_rect(
        geom.box_left,
        geom.box_top,
        geom.box_right - geom.box_left,
        geom.box_bottom - geom.box_top,
        12.0 * scale,
        palette.key,
    );

    // 正文聚焦内嵌高亮
    if state.field == EditorField::Text {
        let inset = 4.0 * scale;
        canvas.fill_round_rect(
            geom.box_left + inset,
            geom.box_top + inset,
            (geom.box_right - geom.box_left - inset * 2.0).max(1.0),
            (geom.text_bottom - geom.box_top - inset).max(1.0),
            9.0 * scale,
            palette.board,
        );
    }

    // 多行正文区（带行内组句下划线 + 品牌色竖线光标 + 自动滚动）
    let body_style = text_style(
        15.5,
        scale,
        FontWeight::REGULAR,
        palette.text,
        palette.text_gamma,
    );
    let active_comp = if state.field == EditorField::Text {
        composing
    } else {
        ""
    };
    let (display_text, display_caret, comp_range) = state
        .text
        .display_with_composing(active_comp, composing_cursor);
    let lines = wrap_text(painter, &display_text, &body_style, geom.text_width);
    let line_h = body_style.line_height.max(18.0 * scale);
    let (caret_line, caret_x) = cursor_position(&lines, display_caret);
    let total_h = lines.len() as f32 * line_h;
    let room = (geom.text_clip_bottom - geom.text_top).max(line_h);
    let cursor_top = caret_line as f32 * line_h;
    let cursor_bottom = cursor_top + line_h;
    let scroll = state
        .text_scroll_px
        .max(cursor_bottom - room)
        .min(cursor_top)
        .clamp(0.0, (total_h - room).max(0.0));

    canvas.push_clip(
        geom.box_left,
        geom.box_top,
        geom.box_right - geom.box_left,
        (geom.text_clip_bottom - geom.box_top).max(1.0),
        0.0,
    );
    if display_text.is_empty() {
        let hint_style = text_style(
            15.5,
            scale,
            FontWeight::REGULAR,
            palette.faint,
            palette.text_gamma,
        );
        let hint = if state.is_clip() {
            "在这里输入"
        } else {
            "在这里输入常用语"
        };
        painter.draw(canvas, hint, &hint_style, geom.text_left, geom.text_top);
    } else {
        for (row, line) in lines.iter().enumerate() {
            let ly = geom.text_top + row as f32 * line_h - scroll;
            if ly + line_h < geom.box_top || ly > geom.text_clip_bottom {
                continue;
            }
            if !line.text.is_empty() {
                painter.draw(canvas, &line.text, &body_style, geom.text_left, ly);
                // 组句中的拼音区间画一条细下划线，和输入框内联组句观感一致
                if let Some((cs, ce)) = comp_range {
                    let s = cs.max(line.char_start);
                    let e = ce.min(line.char_end);
                    if s < e {
                        let x0 = line.edges.get(s - line.char_start).copied().unwrap_or(0.0);
                        let x1 = line.edges.get(e - line.char_start).copied().unwrap_or(x0);
                        let ul_h = (1.25 * scale).max(1.0);
                        canvas.fill_rect(
                            geom.text_left + x0,
                            ly + line_h - ul_h - scale,
                            (x1 - x0).max(1.0),
                            ul_h,
                            palette.brand,
                        );
                    }
                }
            }
        }
    }
    if state.field == EditorField::Text {
        let cx = geom.text_left + caret_x;
        let cy = geom.text_top + cursor_top - scroll;
        canvas.fill_rect(
            cx,
            cy + scale,
            (1.5 * scale).max(1.0),
            (line_h - 2.0 * scale).max(12.0 * scale),
            palette.brand,
        );
    }
    canvas.pop_clip();

    // 右下角字数统计（与 Android `PhraseEditor.kt` 一致）
    let count_label = format!("{}/{}", state.text.char_count(), state.max_text);
    let count_style = text_style(
        11.5,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );
    let count_sz = painter.measure(&count_label, &count_style);
    painter.draw(
        canvas,
        &count_label,
        &count_style,
        (geom.box_right - geom.pad - count_sz.width).max(geom.box_left),
        geom.text_bottom - 10.0 * scale - count_sz.height * 0.5,
    );

    if state.is_clip() {
        return scroll;
    }

    // 常用语底排：左半「输入码：」，右半「目录：」
    let fields_cy = geom.box_bottom - geom.fields_h * 0.5;
    let center_x = geom.box_center_x();
    draw_code_field(
        canvas, painter, &geom, palette, state, fields_cy, center_x, scale,
    );
    draw_group_field(
        canvas,
        painter,
        &geom,
        palette,
        state,
        composing,
        composing_cursor,
        fields_cy,
        center_x,
        scale,
    );
    scroll
}

#[allow(clippy::too_many_arguments)]
fn draw_code_field(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    geom: &PhraseEditorGeom,
    palette: &MobilePalette,
    state: &PhraseEditorState,
    cy: f32,
    center_x: f32,
    scale: f32,
) {
    if state.code_focused() {
        canvas.fill_round_rect(
            geom.box_left + 4.0 * scale,
            cy - 16.0 * scale,
            (center_x - geom.box_left - 4.0 * scale).max(1.0),
            32.0 * scale,
            9.0 * scale,
            palette.board,
        );
    }
    let label_style = text_style(
        13.5,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );
    let label_sz = painter.measure("输入码：", &label_style);
    let label_x = geom.box_left + geom.pad;
    painter.draw(
        canvas,
        "输入码：",
        &label_style,
        label_x,
        cy - label_sz.height * 0.5,
    );

    let val_x = label_x + label_sz.width;
    let code_room = (center_x - val_x - 8.0 * scale).max(12.0 * scale);
    let code_empty = state.code.is_empty();
    let val_style = text_style(
        14.0,
        scale,
        FontWeight::REGULAR,
        if code_empty {
            palette.faint
        } else {
            palette.text
        },
        palette.text_gamma,
    );
    let shown = if code_empty {
        "只收字母，可不填".to_owned()
    } else {
        tail_fit(painter, state.code.as_str(), &val_style, code_room)
    };
    let val_sz = painter.measure(&shown, &val_style);
    canvas.push_clip(
        val_x,
        cy - 18.0 * scale,
        code_room + 4.0 * scale,
        36.0 * scale,
        0.0,
    );
    painter.draw(canvas, &shown, &val_style, val_x, cy - val_sz.height * 0.5);
    if state.code_focused() {
        let caret_x = if code_empty {
            val_x
        } else {
            val_x + val_sz.width + scale
        };
        canvas.fill_rect(
            caret_x.min(center_x - 6.0 * scale),
            cy - 9.0 * scale,
            (1.5 * scale).max(1.0),
            18.0 * scale,
            palette.brand,
        );
    }
    canvas.pop_clip();
}

#[allow(clippy::too_many_arguments)]
fn draw_group_field(
    canvas: &mut Canvas,
    painter: &mut TextPainter,
    geom: &PhraseEditorGeom,
    palette: &MobilePalette,
    state: &PhraseEditorState,
    composing: &str,
    composing_cursor: usize,
    cy: f32,
    center_x: f32,
    scale: f32,
) {
    if state.field == EditorField::Group {
        canvas.fill_round_rect(
            center_x,
            cy - 16.0 * scale,
            (geom.box_right - center_x - 4.0 * scale).max(1.0),
            32.0 * scale,
            9.0 * scale,
            palette.board,
        );
    }
    let left = center_x + geom.pad;
    let label_style = text_style(
        13.5,
        scale,
        FontWeight::REGULAR,
        palette.gloss,
        palette.text_gamma,
    );
    let label_sz = painter.measure("目录：", &label_style);
    painter.draw(
        canvas,
        "目录：",
        &label_style,
        left,
        cy - label_sz.height * 0.5,
    );
    let name_left = left + label_sz.width;

    if state.creating_group {
        let active_comp = if state.field == EditorField::Group {
            composing
        } else {
            ""
        };
        let (display, _, _) = state
            .new_group
            .display_with_composing(active_comp, composing_cursor);
        let empty = display.is_empty();
        let val_style = text_style(
            14.0,
            scale,
            FontWeight::REGULAR,
            if empty { palette.faint } else { palette.text },
            palette.text_gamma,
        );
        let shown = if empty {
            "新分组名"
        } else {
            display.as_str()
        };
        let room = (geom.box_right - geom.pad - name_left).max(12.0 * scale);
        let fitted = painter.fit(shown, &val_style, room).into_owned();
        let sz = painter.measure(&fitted, &val_style);
        canvas.push_clip(
            name_left,
            cy - 18.0 * scale,
            room + 4.0 * scale,
            36.0 * scale,
            0.0,
        );
        painter.draw(canvas, &fitted, &val_style, name_left, cy - sz.height * 0.5);
        if state.field == EditorField::Group {
            let caret_x = if empty {
                name_left
            } else {
                name_left + sz.width + scale
            };
            canvas.fill_rect(
                caret_x.min(geom.box_right - 8.0 * scale),
                cy - 9.0 * scale,
                (1.5 * scale).max(1.0),
                18.0 * scale,
                palette.brand,
            );
        }
        canvas.pop_clip();
    } else {
        let new_label = "＋新建";
        let new_style = text_style(
            13.5,
            scale,
            FontWeight::REGULAR,
            palette.brand,
            palette.text_gamma,
        );
        let new_sz = painter.measure(new_label, &new_style);
        let new_left = (geom.box_right - geom.pad - new_sz.width).max(name_left);
        painter.draw(
            canvas,
            new_label,
            &new_style,
            new_left,
            cy - new_sz.height * 0.5,
        );

        let group_text = format!("{} ›", state.current_group());
        let group_style = text_style(
            14.0,
            scale,
            FontWeight::REGULAR,
            palette.text,
            palette.text_gamma,
        );
        let group_room = (new_left - name_left - 6.0 * scale).max(12.0 * scale);
        let fitted = painter
            .fit(&group_text, &group_style, group_room)
            .into_owned();
        let gsz = painter.measure(&fitted, &group_style);
        painter.draw(
            canvas,
            &fitted,
            &group_style,
            name_left,
            cy - gsz.height * 0.5,
        );
    }
}

/// 码长超出时保留尾部正在输入的字符，前面补 `…`。
fn tail_fit(
    painter: &mut TextPainter,
    text: &str,
    style: &bamboo_slip::TextStyle,
    max_width_px: f32,
) -> String {
    if painter.measure(text, style).width <= max_width_px {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut start = 1usize;
    while start < chars.len() {
        let cand = format!("…{}", chars[start..].iter().collect::<String>());
        if painter.measure(&cand, style).width <= max_width_px {
            return cand;
        }
        start += 1;
    }
    chars
        .last()
        .map_or_else(|| "…".to_owned(), |c| format!("…{c}"))
}

#[allow(dead_code)]
const _: Color = Color::rgba(0, 0, 0, 0);
