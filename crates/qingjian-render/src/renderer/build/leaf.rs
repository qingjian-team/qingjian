//! 叶子节点：文字、图标、拼音行、译文。绑定取不到数据时不产出节点。

use std::ops::Range;

use bamboo_slip::taffy::{Dimension, JustifyContent, LengthPercentageAuto, NodeId, Style};

use super::layout_style;
use super::{Builder, Context};
use crate::frame::{Preedit, PreeditStyle, Tone};
use crate::theme::file::node::{BoxSpec, Direction, NodeKind, NodeSpec, ToneFilter};
use bamboo_slip::RenderError;
use bamboo_slip::{Color, Decoration, Visual};

impl Builder<'_> {
    pub(super) fn leaf(
        &mut self,
        spec: &NodeSpec,
        layout: &BoxSpec,
        ctx: Context,
    ) -> Result<Option<NodeId>, RenderError> {
        let style = layout_style::from_box(layout, self.scale);
        let node = match &spec.kind {
            NodeKind::Text {
                bind,
                text,
                font,
                color,
                diff,
                stroke,
            } => {
                let content = match (bind, text) {
                    (Some(bind), _) => ctx.text(bind),
                    (None, Some(text)) => Some(text.as_str()),
                    (None, None) => None,
                };
                let Some(content) = content else {
                    return Ok(None);
                };
                // 矩阵里只有当前行有序号。序号单独设了字号时各行要一样高、候选落在同一处，空序号画个透明的数字占位
                let placeholder = content.is_empty()
                    && bind.as_deref() == Some("index")
                    && self.theme.sizes_index();
                let (content, color) = if placeholder {
                    ("0", Color::rgba(0, 0, 0, 0))
                } else {
                    (content, self.color(color, ctx))
                };
                let text_style = self.text_style(font, color).stroked(
                    (!placeholder)
                        .then(|| self.stroke(stroke.as_ref(), ctx))
                        .flatten(),
                );
                let ranges = match (bind.as_deref(), diff, ctx.row) {
                    (Some("text"), Some(diff), Some(row)) if !row.row.diff.is_empty() => {
                        Some((&row.row.diff, self.color(diff, ctx)))
                    }
                    _ => None,
                };
                let visual = match ranges {
                    Some((ranges, diff)) => Visual::RichText {
                        text: content.to_owned(),
                        style: text_style,
                        spans: spans(content.len(), ranges, text_style.color, diff),
                    },
                    None => Visual::Text {
                        text: content.to_owned(),
                        style: text_style,
                    },
                };
                let sized_for = bind.as_deref().map_or(&[][..], |bind| ctx.sized_for(bind));
                if sized_for.is_empty() {
                    self.scene.node(style, visual, &[])?
                } else {
                    let own = layout.min_width.unwrap_or(0.0) * self.scale;
                    let width = sized_for
                        .iter()
                        .map(|text| self.text.measure(text, &text_style).width)
                        .fold(own, f32::max);
                    self.reserved(style, visual, width)?
                }
            }
            NodeKind::Icon { icon, size, color } => {
                let size = size * self.scale;
                let mut style = style;
                if layout.width.is_none() {
                    style.size.width = Dimension::length(size);
                }
                if layout.height.is_none() {
                    style.size.height = Dimension::length(size);
                }
                let visual = Visual::Icon {
                    icon: icon.painter(),
                    size,
                    color: self.color(color, ctx),
                };
                self.scene.node(style, visual, &[])?
            }
            NodeKind::Preedit { .. } => {
                let Some(preedit) = &ctx.frame.preedit else {
                    return Ok(None);
                };
                self.preedit(spec, preedit, style, ctx)?
            }
            NodeKind::Annotation {
                bind,
                font,
                gloss,
                fresh,
                faint,
                pos,
                separator,
                tones,
                senses,
                stroke,
            } => {
                let Some(segments) = ctx.annotation(bind) else {
                    return Ok(None);
                };
                // 挑完是空的也留着节点（与没有译文时一样）：主题写了高度就照样占住这一行，几列对得齐
                let segments = pick_segments(segments, tones.as_deref(), *senses);
                let stroke = self.stroke(stroke.as_ref(), ctx);
                // 点译文上屏的是哪个候选的译词：候选那一列的是它自己，横排底下那行是高亮的那个
                let candidate = match bind.as_str() {
                    "annotation" => ctx.row.map(|row| row.index),
                    "highlighted.annotation" => ctx.frame.highlighted,
                    _ => None,
                };
                let mut children = Vec::with_capacity(segments.len());
                for ((segment, tone), sense) in segments {
                    let color = match tone {
                        // 码是词本身的属性，与译文同一个淡色
                        Tone::Gloss | Tone::Code => gloss,
                        Tone::Fresh => fresh,
                        Tone::Faint => faint,
                        Tone::Pos => pos.as_ref().unwrap_or(faint),
                        Tone::Separator => separator.as_ref().unwrap_or(faint),
                    };
                    let visual = Visual::Text {
                        text: segment.clone(),
                        style: self
                            .styled(self.theme.annotation_font_ref(font), self.color(color, ctx))
                            .stroked(stroke),
                    };
                    let child = self.scene.node(Style::default(), visual, &[])?;
                    if let Some(candidate) = candidate
                        && !matches!(tone, Tone::Separator | Tone::Code)
                    {
                        self.sense_nodes.push((candidate, sense, child));
                    }
                    children.push(child);
                }
                // 横排等场景保留译文槽位但当前候选无译文时，按字体实际行高占住一行，避免高度跳动（并随用户译文字号缩放）
                if children.is_empty() && layout.height.is_none() {
                    let line_height = self.theme.annotation_font_ref(font).line_height * self.scale;
                    let mut strut = Style::default();
                    strut.size.height = Dimension::length(line_height);
                    children.push(self.scene.node(strut, Visual::Group, &[])?);
                }
                self.scene.node(
                    layout_style::flex(style, Direction::Row),
                    Visual::Group,
                    &children,
                )?
            }
            NodeKind::Frame { .. } | NodeKind::Use { .. } | NodeKind::Repeat { .. } => {
                return Ok(None);
            }
        };
        self.apply_layer(node, layout, ctx, true);
        Ok(Some(node))
    }

    /// 至少 `width` 像素宽的一格，内容居中。
    fn reserved(
        &mut self,
        mut style: Style,
        visual: Visual,
        width: f32,
    ) -> Result<NodeId, RenderError> {
        let content = self.scene.node(Style::default(), visual, &[])?;
        style.min_size.width = LengthPercentageAuto::length(width);
        style.justify_content = JustifyContent::CENTER;
        let style = layout_style::flex(style, Direction::Row);
        self.scene.node(style, Visual::Group, &[content])
    }

    /// 拼音各段 + 行尾留出光标宽度；光标绝对定位在光标前文字的宽度处，最后画、压在字形上。
    fn preedit(
        &mut self,
        spec: &NodeSpec,
        preedit: &Preedit,
        style: Style,
        ctx: Context,
    ) -> Result<NodeId, RenderError> {
        let NodeKind::Preedit {
            font,
            typed,
            rest,
            struck,
            caret,
            stroke,
        } = &spec.kind
        else {
            return self.scene.node(style, Visual::Group, &[]);
        };
        let stroke = self.stroke(stroke.as_ref(), ctx);
        let preedit_font = self.theme.preedit_font_ref(font);
        let typed_style = self
            .styled(preedit_font, self.color(typed, ctx))
            .stroked(stroke);
        let mut children = Vec::with_capacity(preedit.segments.len() + 2);
        for segment in &preedit.segments {
            let text_style = match segment.style {
                PreeditStyle::Typed => typed_style,
                PreeditStyle::Rest => self
                    .styled(preedit_font, self.color(rest, ctx))
                    .stroked(stroke),
                // 辅码码段：与剩余拼音同色，再压一道下划线区分
                PreeditStyle::AuxCode => self
                    .styled(preedit_font, self.color(rest, ctx))
                    .stroked(stroke)
                    .decorated(Decoration::Underline),
                PreeditStyle::Pinned => typed_style.decorated(Decoration::Underline),
                PreeditStyle::Struck => self
                    .styled(preedit_font, self.color(struck, ctx))
                    .stroked(stroke)
                    .decorated(Decoration::Strikethrough),
            };
            let visual = Visual::Text {
                text: segment.text.clone(),
                style: text_style,
            };
            children.push(self.scene.node(Style::default(), visual, &[])?);
        }
        let caret_width = caret.width * self.scale;
        let spacer = Style {
            size: bamboo_slip::taffy::Size {
                width: Dimension::length(caret_width),
                height: Dimension::length(0.0),
            },
            ..Style::default()
        };
        children.push(self.scene.node(spacer, Visual::Group, &[])?);
        let text = preedit.text();
        let caret_x = if preedit.cursor == 0 {
            0.0
        } else if preedit.cursor >= text.chars().count() {
            self.text.measure(&text, &typed_style).width
        } else {
            self.text
                .measure(&preedit.before_cursor(), &typed_style)
                .width
        };
        let caret_style = Style {
            position: bamboo_slip::taffy::Position::Absolute,
            inset: bamboo_slip::taffy::Rect {
                left: bamboo_slip::taffy::LengthPercentageAuto::length(caret_x),
                right: bamboo_slip::taffy::LengthPercentageAuto::auto(),
                top: bamboo_slip::taffy::LengthPercentageAuto::length(0.0),
                bottom: bamboo_slip::taffy::LengthPercentageAuto::auto(),
            },
            size: bamboo_slip::taffy::Size {
                width: Dimension::length(caret_width),
                height: Dimension::length(typed_style.line_height),
            },
            ..Style::default()
        };
        let visual = Visual::solid(self.color(&caret.color, ctx), 0.0);
        children.push(self.scene.node(caret_style, visual, &[])?);
        // 各段字号相同，按敲的那段的样式一遍整形量出全部字符边界
        let edges = self.text.char_edges(&text, &typed_style);
        let row = self.scene.node(
            layout_style::flex(style, Direction::Row),
            Visual::Group,
            &children,
        )?;
        self.preedit_node = Some((row, edges));
        Ok(row)
    }
}

/// 把差异范围铺成首尾相接盖满整段的片段：范围里是 `diff` 色，其余是 `plain` 色。
fn spans(
    len: usize,
    ranges: &[Range<usize>],
    plain: Color,
    diff: Color,
) -> Vec<(Range<usize>, Color)> {
    let mut spans = Vec::with_capacity(ranges.len() * 2 + 1);
    let mut at = 0;
    for range in ranges.iter().filter(|range| range.end <= len) {
        if range.start > at {
            spans.push((at..range.start, plain));
        }
        spans.push((range.clone(), diff));
        at = range.end;
    }
    if at < len {
        spans.push((at..len, plain));
    }
    spans
}

/// 按 `senses`（前几个义项，按分隔数）与 `tones`（只要哪几种片段）挑出要画的片段，各带它属于第几个义项（前面有几个分隔）。
fn pick_segments<'a>(
    segments: &'a [(String, Tone)],
    tones: Option<&[ToneFilter]>,
    senses: Option<usize>,
) -> Vec<(&'a (String, Tone), usize)> {
    let mut seen = 0;
    segments
        .iter()
        .map(|segment| {
            if segment.1 == Tone::Separator {
                seen += 1;
            }
            (segment, seen)
        })
        .take_while(|(_, seen)| senses.is_none_or(|senses| *seen < senses))
        .filter(|((_, tone), _)| tones.is_none_or(|tones| tones.iter().any(|t| t.matches(*tone))))
        .collect()
}

#[cfg(test)]
mod tests {
    use bamboo_slip::Color;

    use super::{pick_segments, spans};
    use crate::frame::Tone;
    use crate::theme::file::node::ToneFilter;

    fn texts(picked: Vec<(&(String, Tone), usize)>) -> Vec<&str> {
        picked.iter().map(|((text, _), _)| text.as_str()).collect()
    }

    /// 「事先一边输入中文整句」（30 字节）：「事先」「整句」和首选不同，其余是原色，片段首尾相接。
    #[test]
    #[allow(clippy::single_range_in_vec_init)]
    fn diff_spans_cover_the_whole_text() {
        let plain = Color::rgb(0, 0, 0);
        let diff = Color::rgb(255, 0, 0);
        assert_eq!(
            spans(30, &[0..6, 24..30], plain, diff),
            [(0..6, diff), (6..24, plain), (24..30, diff)]
        );
        assert_eq!(
            spans(30, &[24..30], plain, diff),
            [(0..24, plain), (24..30, diff)]
        );
    }

    #[test]
    fn picks_by_tone_and_sense() {
        let segments: Vec<(String, Tone)> = [
            ("int. ", Tone::Pos),
            ("hello", Tone::Gloss),
            (" · ", Tone::Separator),
            ("int. ", Tone::Pos),
            ("hi", Tone::Fresh),
        ]
        .into_iter()
        .map(|(text, tone)| (text.to_owned(), tone))
        .collect();
        assert_eq!(texts(pick_segments(&segments, None, None)).len(), 5);
        assert_eq!(
            texts(pick_segments(&segments, Some(&[ToneFilter::Pos]), Some(1))),
            ["int. "]
        );
        assert_eq!(
            texts(pick_segments(
                &segments,
                Some(&[ToneFilter::Gloss, ToneFilter::Fresh]),
                None
            )),
            ["hello", "hi"]
        );
        assert_eq!(
            texts(pick_segments(&segments, None, Some(1))),
            ["int. ", "hello"]
        );
    }
}
