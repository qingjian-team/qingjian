//! 框：flex 排子节点；带 `table` 时排成表格——`repeat` 出来的每份组件是一行，它的子节点依次是各列。
//!
//! 表格各列取各行最宽，最后补一列 `1fr` 吃掉剩余宽度，这样 `span: row` 的节点（高亮条）能横跨整个表格宽；
//! 列间距由各格的外边距给（grid 的 gap 会让补的那一列也多出一个间距）。

use bamboo_slip::taffy::prelude::{FromFr, TaffyAuto, TaffyGridLine, minmax};
use bamboo_slip::taffy::{
    AlignContent, AlignItems, Display, FlexDirection, GridPlacement, GridTemplateComponent,
    JustifyContent, Line, MaxTrackSizingFunction, MinTrackSizingFunction, NodeId, Position, Style,
};

use super::layout_style;
use super::{Builder, Context};
use crate::theme::Theme;
use crate::theme::file::ColorSpec;
use crate::theme::file::node::{BoxSpec, FillSpec, NodeKind, NodeSpec, RepeatSpec, Span, StopSpec};
use bamboo_slip::Color;
use bamboo_slip::RenderError;
use bamboo_slip::{BoxPaint, Fill, NineSlice, SliceRepeat, Visual};

impl Builder<'_> {
    pub(super) fn frame(
        &mut self,
        spec: &NodeSpec,
        layout: &BoxSpec,
        ctx: Context,
        out: &mut Vec<NodeId>,
    ) -> Result<(), RenderError> {
        let NodeKind::Frame {
            direction,
            fill,
            border,
            radius,
            clip,
            table,
            children,
        } = &spec.kind
        else {
            return Ok(());
        };
        // 第一个实例化的框就是窗口根节点
        let material = self.material_root.take();
        let radius = match (&material, self.material_corner) {
            (Some(_), Some(corner)) => corner,
            _ => *radius,
        };
        if material.is_some() {
            self.root_radius = radius * self.scale;
        }
        let fill = match &material {
            Some(tint) => tint.as_ref().map(|tint| FillSpec::Color(tint.clone())),
            None => fill.clone(),
        };
        let visual = if fill.is_some() || border.is_some() {
            Visual::Box(BoxPaint {
                fill: fill.as_ref().and_then(|fill| self.fill(fill, ctx)),
                border: border
                    .as_ref()
                    .map(|border| (border.width * self.scale, self.color(&border.color, ctx))),
                radius: radius * self.scale,
            })
        } else {
            Visual::Group
        };
        let base = layout_style::from_box(layout, self.scale);
        let node = match table {
            Some(table) => {
                let (cells, columns) = self.table_cells(children, ctx)?;
                let mut template = vec![GridTemplateComponent::AUTO; columns];
                template.push(GridTemplateComponent::from_fr(1.0));
                let style = Style {
                    display: Display::Grid,
                    grid_template_columns: template,
                    // 行高至少是主题写的（随设置里的候选字号缩放），内容更高时撑开，不会压到下一行
                    grid_auto_rows: vec![minmax(
                        MinTrackSizingFunction::length(
                            table.row_height * self.theme.candidate_scale() * self.scale,
                        ),
                        MaxTrackSizingFunction::auto(),
                    )],
                    justify_content: JustifyContent::START,
                    align_content: AlignContent::START,
                    align_items: AlignItems::START,
                    justify_items: AlignItems::START,
                    ..base
                };
                self.scene.node(style, visual, &cells)?
            }
            None => {
                let before = self.candidate_nodes.len();
                let mut nodes = Vec::with_capacity(children.len());
                for child in children {
                    match self.matrix(child, layout.gap, ctx)? {
                        Some(grid) => nodes.push(grid),
                        None => self.node(child, ctx, &BoxSpec::default(), &mut nodes)?,
                    }
                }
                let mut style = layout_style::flex(base, *direction);
                // 只翻转包含候选列表的纵向容器，保留行内布局、装饰层叠和按钮顺序。
                if ctx.reverse_vertical
                    && ctx.row.is_none()
                    && self.candidate_nodes.len() > before
                    && style.flex_direction == FlexDirection::Column
                {
                    style.flex_direction = FlexDirection::ColumnReverse;
                    for &child in &nodes {
                        self.scene.restyle(child, |style| {
                            if style.position != Position::Absolute {
                                std::mem::swap(&mut style.margin.top, &mut style.margin.bottom);
                            }
                        })?;
                    }
                }
                if style.flex_direction == FlexDirection::Row
                    && children.iter().any(|child| self.resized(&child.kind))
                {
                    self.scene.add_baseline_row(nodes.clone());
                }
                self.scene.node(style, visual, &nodes)?
            }
        };
        if *clip {
            self.scene.set_clip(node, radius * self.scale);
        }
        // 垫了材质的窗口由系统画阴影
        self.apply_layer(node, layout, ctx, material.is_none());
        out.push(node);
        Ok(())
    }

    /// 序号或拼音单独设了字号后，主题按原字号手调的上边距对不齐：装着它们的横排框要按基线对齐。
    /// 没单独设时不对齐，画面与主题写的一样。
    fn resized(&self, kind: &NodeKind) -> bool {
        match kind {
            NodeKind::Preedit { .. } => self.theme.sizes_preedit(),
            NodeKind::Text { bind, .. } => {
                self.theme.sizes_index() && bind.as_deref() == Some("index")
            }
            NodeKind::Repeat { .. } => self.theme.sizes_index(),
            _ => false,
        }
    }

    /// 填充写法 → 画法，颜色按当前数据与外观取值。
    fn fill(&self, fill: &FillSpec, ctx: Context) -> Option<Fill> {
        resolve_fill(self.theme, self.scale, fill, |color| self.color(color, ctx))
    }

    /// 表格的格子（已放好行列）与列数。
    fn table_cells(
        &mut self,
        children: &[NodeSpec],
        ctx: Context,
    ) -> Result<(Vec<NodeId>, usize), RenderError> {
        let theme = self.theme;
        let mut cells = Vec::new();
        let mut columns = 0;
        for child in children {
            if child.when.as_deref().is_some_and(|when| !ctx.holds(when)) {
                continue;
            }
            let NodeKind::Repeat { bind, component } = &child.kind else {
                continue;
            };
            let (Some(rows), Some(component)) =
                (ctx.list(bind), theme.file().components.get(component))
            else {
                continue;
            };
            let NodeKind::Frame {
                children: row_cells,
                ..
            } = &component.kind
            else {
                continue;
            };
            for (i, row) in rows.iter().enumerate() {
                let row_ctx = ctx.with_row(row, i, rows.len());
                // 倒着排：第一个候选放进最后一行
                let line = if ctx.frame.reversed {
                    rows.len() - i
                } else {
                    i + 1
                };
                let grid_row = Line {
                    start: GridPlacement::from_line_index(line as i16),
                    end: GridPlacement::AUTO,
                };
                let mut column = 0;
                let mut aligned = Vec::with_capacity(row_cells.len());
                for cell in row_cells {
                    let mut built = Vec::with_capacity(1);
                    self.node(cell, row_ctx, &BoxSpec::default(), &mut built)?;
                    let span = cell.layout.span == Some(Span::Row);
                    for node in built {
                        let grid_column = if span {
                            Line {
                                start: GridPlacement::from_line_index(1),
                                end: GridPlacement::from_line_index(-1),
                            }
                        } else {
                            column += 1;
                            Line {
                                start: GridPlacement::from_line_index(column as i16),
                                end: GridPlacement::AUTO,
                            }
                        };
                        self.scene
                            .place(node, grid_row.clone(), grid_column, span)?;
                        if !span {
                            aligned.push(node);
                        }
                        self.candidate_nodes.push((i, node));
                        cells.push(node);
                    }
                }
                self.scene.add_baseline_row(aligned);
                columns = columns.max(column);
            }
        }
        Ok((cells, columns))
    }
}

/// 填充写法 → 画法：颜色交给 `color` 解析，图片从主题素材取（没有就不画；SVG 不管 `scale`，它的单位就是点）。
pub(in crate::renderer) fn resolve_fill(
    theme: &Theme,
    scale: f32,
    fill: &FillSpec,
    color: impl Fn(&ColorSpec) -> Color,
) -> Option<Fill> {
    let stops = |stops: &[StopSpec]| -> Vec<(Color, f32)> {
        let last = stops.len().saturating_sub(1).max(1) as f32;
        stops
            .iter()
            .enumerate()
            .map(|(i, stop)| match stop {
                StopSpec::At(spec, position) => (color(spec), *position),
                StopSpec::Even(spec) => (color(spec), i as f32 / last),
            })
            .collect()
    };
    Some(match fill.for_appearance(theme.is_dark()) {
        FillSpec::Color(spec) => Fill::Solid(color(spec)),
        FillSpec::Linear { linear, stops: s } => Fill::Linear {
            angle: *linear,
            stops: stops(s),
        },
        FillSpec::Radial { radial, stops: s } => Fill::Radial {
            center: *radial,
            stops: stops(s),
        },
        FillSpec::Image {
            image,
            slice,
            scale: image_scale,
            repeat,
        } => {
            // 平铺不写切边时整张图当中间那块铺
            let slice = match (slice, repeat) {
                (Some(edges), _) => Some(NineSlice {
                    edges: *edges,
                    repeat: slice_repeat(*repeat),
                }),
                (None, RepeatSpec::Round) => Some(NineSlice {
                    edges: [0.0; 4],
                    repeat: SliceRepeat::Round,
                }),
                (None, RepeatSpec::Stretch) => None,
            };
            match theme.svg(image) {
                Some(svg) => Fill::Svg {
                    image: svg,
                    slice,
                    px_per_unit: scale,
                },
                None => Fill::Image {
                    pixmap: theme.image(image)?,
                    slice,
                    pixels_per_px: image_scale / scale,
                },
            }
        }
        FillSpec::Adaptive { .. } => unreachable!("for_appearance resolves adaptive fills"),
    })
}

fn slice_repeat(repeat: RepeatSpec) -> SliceRepeat {
    match repeat {
        RepeatSpec::Stretch => SliceRepeat::Stretch,
        RepeatSpec::Round => SliceRepeat::Round,
    }
}
