//! 表格的列：宽度定义、放不下时先藏哪几列，与一格的布局。

use taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentageAuto, NodeId, Overflow,
    Point, Size, Style,
};

use super::super::WidgetTheme;
use crate::error::RenderError;
use crate::scene::Visual;
use crate::ui::Ui;

/// 列宽定义：固定点数或按比例伸缩。
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColumnWidth {
    Fixed(f32),
    Flex(f32),
}

/// 表格的一列定义。
#[derive(Debug, Clone, Copy)]
pub struct TableColumn<'a> {
    pub header: &'a str,

    pub width: ColumnWidth,

    /// 伸缩列想要的最小宽度（点）：不到就先藏次要列，没得藏了才再压窄。
    pub min_width: f32,

    /// 放不下时藏掉的次序，小的先藏；`None` 一直显示。
    pub hide_order: Option<u8>,
}

impl<'a> TableColumn<'a> {
    pub const fn fixed(header: &'a str, width: f32) -> Self {
        Self {
            header,
            width: ColumnWidth::Fixed(width),
            min_width: 0.0,
            hide_order: None,
        }
    }

    pub const fn flex(header: &'a str, weight: f32) -> Self {
        Self {
            header,
            width: ColumnWidth::Flex(weight),
            min_width: 0.0,
            hide_order: None,
        }
    }

    pub const fn min_width(self, points: f32) -> Self {
        Self {
            min_width: points,
            ..self
        }
    }

    pub const fn hide_order(self, order: u8) -> Self {
        Self {
            hide_order: Some(order),
            ..self
        }
    }
}

/// 在 `available` 点宽里各列显不显示：伸缩列够不到自己的最小宽度时，按次序藏掉次要列。
/// `gap` 是列间距，`available` 已扣掉表格自己的勾选、开关、操作列。
pub(super) fn visible_columns(columns: &[TableColumn<'_>], available: f32, gap: f32) -> Vec<bool> {
    let mut shown = vec![true; columns.len()];
    loop {
        let visible = || {
            columns
                .iter()
                .zip(&shown)
                .filter_map(|(column, &on)| on.then_some(column))
        };
        let gaps = gap * visible().count().saturating_sub(1) as f32;
        let fixed: f32 = visible()
            .filter_map(|column| match column.width {
                ColumnWidth::Fixed(width) => Some(width),
                ColumnWidth::Flex(_) => None,
            })
            .sum();
        let weights: f32 = visible()
            .filter_map(|column| match column.width {
                ColumnWidth::Flex(weight) => Some(weight),
                ColumnWidth::Fixed(_) => None,
            })
            .sum();
        let free = available - fixed - gaps;
        let fits = visible().all(|column| match column.width {
            ColumnWidth::Flex(weight) => free * weight / weights >= column.min_width,
            ColumnWidth::Fixed(_) => true,
        });
        let next = (0..columns.len())
            .filter(|&index| shown[index])
            .filter_map(|index| Some((columns[index].hide_order?, index)))
            .min();
        match next {
            Some((_, index)) if !fits => shown[index] = false,
            _ => return shown,
        }
    }
}

pub(super) fn column_slot<M>(
    ui: &mut Ui<M>,
    theme: &WidgetTheme,
    col: &TableColumn<'_>,
    child: NodeId,
) -> Result<NodeId, RenderError> {
    let style = match col.width {
        ColumnWidth::Fixed(width) => Style {
            size: Size {
                width: Dimension::length(theme.px(width)),
                height: Dimension::auto(),
            },
            flex_shrink: 0.0,
            overflow: Point {
                x: Overflow::Hidden,
                y: Overflow::Hidden,
            },
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::CENTER,
            align_items: AlignItems::STRETCH,
            ..Style::default()
        },
        ColumnWidth::Flex(weight) => Style {
            flex_grow: weight,
            flex_shrink: 1.0,
            flex_basis: Dimension::length(0.0),
            min_size: Size {
                width: LengthPercentageAuto::length(0.0),
                height: LengthPercentageAuto::auto(),
            },
            overflow: Point {
                x: Overflow::Hidden,
                y: Overflow::Hidden,
            },
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::CENTER,
            align_items: AlignItems::STRETCH,
            ..Style::default()
        },
    };
    let node = ui.scene().node(style, Visual::Group, &[child])?;
    ui.scene().set_clip(node, 0.0);
    Ok(node)
}

pub(super) fn fixed_slot<M>(
    ui: &mut Ui<M>,
    theme: &WidgetTheme,
    width: f32,
    child: NodeId,
) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(theme.px(width)),
                height: Dimension::auto(),
            },
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::CENTER,
            ..Style::default()
        },
        Visual::Group,
        &[child],
    )
}

pub(super) fn empty_slot<M>(
    ui: &mut Ui<M>,
    theme: &WidgetTheme,
    width: f32,
) -> Result<NodeId, RenderError> {
    ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(theme.px(width)),
                height: Dimension::length(1.0),
            },
            flex_shrink: 0.0,
            ..Style::default()
        },
        Visual::Group,
        &[],
    )
}

#[cfg(test)]
mod tests {
    use super::{TableColumn, visible_columns};

    /// 主要列够不到最小宽度时，按次序藏次要列；够了就不再藏，主要列一直在。
    #[test]
    fn minor_columns_hide_in_order_when_the_main_one_gets_too_narrow() {
        let columns = [
            TableColumn::fixed("code", 80.0),
            TableColumn::flex("text", 1.0).min_width(120.0),
            TableColumn::fixed("slot", 40.0).hide_order(1),
            TableColumn::fixed("note", 120.0).hide_order(0),
        ];
        let shown = |width| visible_columns(&columns, width, 10.0);
        assert_eq!(shown(390.0), [true, true, true, true]);
        assert_eq!(shown(389.0), [true, true, true, false]);
        assert_eq!(shown(259.0), [true, true, false, false]);
        assert_eq!(shown(50.0), [true, true, false, false]);
    }
}
