//! 数据表格的虚拟滚动渲染实现：分 macOS 与 Windows / Linux 两种布局，仅构建视口附近可见行。

use std::hash::Hash;
use std::sync::Arc;

use taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentage, LengthPercentageAuto,
    NodeId, Position, Rect, Size, Style,
};

use super::super::WidgetTheme;
use super::super::checkbox::Checkbox;
use super::super::link::Link;
use super::super::parts::{label, row, size, solid, truncated};
use super::super::scroll_area::ScrollArea;
use super::super::switch::Switch;
use super::super::theme::Look;
use super::columns::{column_slot, empty_slot, fixed_slot, visible_columns};
use super::controls::{DotsIcon, TrashIcon, compact_switch, danger_link, icon_action};
use super::{DataTable, RowMeta, TableEvent, table_row_key};
use crate::error::RenderError;
use crate::scene::Visual;
use crate::ui::{Interact, KeyCode, Ui};

/// 视口上下额外多建几行缓冲，快速滚动时不闪白。
const OVERSCAN: usize = 4;

/// 两种布局的几何参数（点）。
struct Metrics {
    mac: bool,
    row_height: f32,
    header_height: f32,
    col_gap: f32,
    pad_left: f32,
    pad_right: f32,
    check_col: f32,
    switch_col: f32,
    action_col: f32,
    radius: f32,
    border: f32,
}

impl Metrics {
    fn for_look(theme: &WidgetTheme) -> Self {
        if theme.look == Look::Mac {
            Self {
                mac: true,
                row_height: 28.0,
                header_height: 26.0,
                col_gap: 8.0,
                pad_left: 12.0,
                pad_right: 12.0,
                check_col: 18.0,
                switch_col: 28.0,
                action_col: 24.0,
                radius: 10.0,
                border: 0.5,
            }
        } else {
            Self {
                mac: false,
                row_height: 36.0,
                header_height: 36.0,
                col_gap: 12.0,
                pad_left: 16.0,
                pad_right: 8.0,
                check_col: 24.0,
                switch_col: 44.0,
                action_col: 32.0,
                radius: theme.radius * 1.5,
                border: 1.0,
            }
        }
    }

    /// 勾选框边长（点）。
    fn check_side(&self) -> f32 {
        if self.mac { 14.0 } else { 16.0 }
    }

    /// 一行里数据列以外占的宽度（点）：左右留白、勾选、开关与操作列，连同它们与数据列的间距。
    fn chrome(&self, enable_column: bool) -> f32 {
        let extra = |on: bool, width: f32| if on { width + self.col_gap } else { 0.0 };
        self.pad_left
            + self.pad_right
            + self.border * 2.0
            + extra(true, self.check_col)
            + extra(enable_column, self.switch_col)
            + extra(true, self.action_col)
    }
}

impl<'a> DataTable<'a> {
    pub fn build<M: Clone + 'static>(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_event: impl Fn(TableEvent) -> M + Clone + 'static,
        mut row_meta: impl FnMut(usize) -> RowMeta,
        mut build_cells: impl FnMut(
            &mut Ui<M>,
            usize,
            RowMeta,
            bool,
        ) -> Result<Vec<NodeId>, RenderError>,
    ) -> Result<NodeId, RenderError> {
        let metrics = Metrics::for_look(theme);
        let colors = &theme.colors;
        ui.scope(local, |ui| -> Result<NodeId, RenderError> {
            let scroller_key = ui.key("scroll");
            let ((_, offset_y), extent) = ui.scroll(scroller_key);
            let row_px = theme.px(metrics.row_height);
            let min_body_px = theme.px(metrics.row_height * self.min_rows as f32);
            let viewport_px = extent.map_or(min_body_px, |e| e.viewport.1.max(min_body_px));

            if let Some(target) = self.state.scroll_target
                && target < self.row_count
                && self.state.scroll_epoch > 0
            {
                let start = target as f32 * row_px;
                ui.scroll_into_range(scroller_key, start, start + row_px, self.state.scroll_epoch);
            }

            let shown = match self.width {
                Some(width) => visible_columns(
                    self.columns,
                    width - metrics.chrome(self.enable_column),
                    metrics.col_gap,
                ),
                None => vec![true; self.columns.len()],
            };
            let header = self.build_header(ui, theme, &metrics, &shown, &on_event)?;
            let divider = ui.scene().node(
                Style {
                    size: size(None, Some(theme.px(metrics.border).max(1.0))),
                    flex_shrink: 0.0,
                    ..Style::default()
                },
                Visual::solid(colors.line, 0.0),
                &[],
            )?;

            let body_content = if self.row_count == 0 {
                let empty_h = extent
                    .map_or(min_body_px, |e| e.viewport.1)
                    .max(theme.px(48.0));
                let empty = label(
                    ui,
                    theme,
                    self.labels.empty,
                    theme.font.size,
                    400,
                    colors.secondary,
                )?;
                ui.scene().node(
                    Style {
                        size: Size {
                            width: Dimension::percent(1.0),
                            height: Dimension::length(empty_h),
                        },
                        justify_content: JustifyContent::CENTER,
                        align_items: AlignItems::CENTER,
                        ..Style::default()
                    },
                    Visual::Group,
                    &[empty],
                )?
            } else {
                let first_vis = (offset_y / row_px).floor().max(0.0) as usize;
                let from = first_vis
                    .saturating_sub(OVERSCAN)
                    .min(self.row_count.saturating_sub(1));
                let visible = (viewport_px / row_px).ceil() as usize + OVERSCAN * 2;
                let to = (from + visible).min(self.row_count);
                let mut rows = Vec::with_capacity(to.saturating_sub(from));
                for index in from..to {
                    let meta = row_meta(index);
                    let selected = self.state.is_selected(meta.id);
                    let cells = build_cells(ui, index, meta, selected)?;
                    rows.push(self.build_row(
                        ui, theme, &metrics, &shown, index, meta, selected, cells, &on_event,
                    )?);
                }
                let slice = ui.scene().node(
                    Style {
                        position: Position::Absolute,
                        inset: Rect {
                            left: LengthPercentageAuto::length(0.0),
                            right: LengthPercentageAuto::length(0.0),
                            top: LengthPercentageAuto::length(from as f32 * row_px),
                            bottom: LengthPercentageAuto::auto(),
                        },
                        flex_direction: FlexDirection::Column,
                        ..Style::default()
                    },
                    Visual::Group,
                    &rows,
                )?;
                ui.scene().node(
                    Style {
                        size: Size {
                            width: Dimension::percent(1.0),
                            height: Dimension::length(self.row_count as f32 * row_px),
                        },
                        ..Style::default()
                    },
                    Visual::Group,
                    &[slice],
                )?
            };

            let scroll_node = ScrollArea::new(Style {
                flex_grow: 1.0,
                flex_basis: Dimension::length(0.0),
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::auto(),
                },
                min_size: Size {
                    width: LengthPercentageAuto::length(0.0),
                    height: LengthPercentageAuto::length(min_body_px),
                },
                ..Style::default()
            })
            .build(ui, theme, "scroll", body_content)?;

            let radius = theme.px(metrics.radius);
            let min_card_px =
                min_body_px + theme.px(metrics.header_height) + theme.px(metrics.border).max(1.0);
            let card = ui.scene().node(
                Style {
                    flex_grow: 1.0,
                    flex_shrink: 0.0,
                    flex_direction: FlexDirection::Column,
                    min_size: Size {
                        width: LengthPercentageAuto::length(0.0),
                        height: LengthPercentageAuto::length(min_card_px),
                    },
                    ..Style::default()
                },
                solid(
                    Some(colors.surface),
                    Some((theme.px(metrics.border).max(1.0), colors.line)),
                    radius,
                ),
                &[header, divider, scroll_node],
            )?;
            ui.scene().set_clip(card, radius);

            let key = ui.key("grid");
            let selected_count = self.selected_count;
            let editable = self.editable_rows;
            let mac = metrics.mac;
            let on_key_event = on_event.clone();
            ui.interact(
                card,
                key,
                Interact::new()
                    .focusable()
                    .on_key(move |press| match &press.key {
                        KeyCode::ArrowDown => Some(on_key_event(TableEvent::KeyStep {
                            delta: 1,
                            shift: press.modifiers.shift,
                        })),
                        KeyCode::ArrowUp => Some(on_key_event(TableEvent::KeyStep {
                            delta: -1,
                            shift: press.modifiers.shift,
                        })),
                        KeyCode::Character(ch)
                            if press.modifiers.command
                                && !press.modifiers.alt
                                && ch.eq_ignore_ascii_case("a") =>
                        {
                            Some(on_key_event(TableEvent::SelectAll))
                        }
                        KeyCode::Escape if selected_count > 0 => {
                            Some(on_key_event(TableEvent::ClearSelection))
                        }
                        KeyCode::Enter if selected_count == 1 && editable => {
                            Some(on_key_event(TableEvent::OpenSelected))
                        }
                        KeyCode::Delete if selected_count > 0 => {
                            Some(on_key_event(TableEvent::DeleteSelected))
                        }
                        KeyCode::Backspace if mac && selected_count > 0 => {
                            Some(on_key_event(TableEvent::DeleteSelected))
                        }
                        _ => None,
                    }),
            );

            let status = self.build_status_bar(ui, theme, &metrics, &on_event)?;
            ui.scene().node(
                Style {
                    flex_grow: 1.0,
                    flex_direction: FlexDirection::Column,
                    gap: Size {
                        width: LengthPercentage::length(0.0),
                        height: LengthPercentage::length(theme.px(if metrics.mac {
                            4.0
                        } else {
                            6.0
                        })),
                    },
                    min_size: Size {
                        width: LengthPercentageAuto::length(0.0),
                        height: LengthPercentageAuto::auto(),
                    },
                    ..Style::default()
                },
                Visual::Group,
                &[card, status],
            )
        })
    }

    fn build_header<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        metrics: &Metrics,
        shown: &[bool],
        on_event: &(impl Fn(TableEvent) -> M + Clone + 'static),
    ) -> Result<NodeId, RenderError> {
        let mut cells = Vec::new();
        let text_size = theme.small;
        let all_selected = self.row_count > 0 && self.selected_count == self.row_count;
        let mixed = self.selected_count > 0 && self.selected_count < self.row_count;
        let check = Checkbox::new(all_selected, "")
            .mixed(mixed)
            .size(metrics.check_side())
            .disabled(self.row_count == 0)
            .build(
                ui,
                theme,
                "header-select",
                on_event(TableEvent::ToggleSelectAll),
            )?;
        cells.push(fixed_slot(ui, theme, metrics.check_col, check)?);

        for (col, _) in self.columns.iter().zip(shown).filter(|(_, shown)| **shown) {
            let title = label(
                ui,
                theme,
                col.header,
                text_size,
                400,
                theme.colors.secondary,
            )?;
            cells.push(column_slot(ui, theme, col, title)?);
        }

        if self.enable_column {
            let title = label(
                ui,
                theme,
                self.labels.enable_column,
                text_size,
                400,
                theme.colors.secondary,
            )?;
            cells.push(fixed_slot(ui, theme, metrics.switch_col, title)?);
        }

        // 行尾操作列占位，让表头与数据列对齐
        cells.push(empty_slot(ui, theme, metrics.action_col)?);

        ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                flex_shrink: 0.0,
                gap: Size {
                    width: LengthPercentage::length(theme.px(metrics.col_gap)),
                    height: LengthPercentage::length(0.0),
                },
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::length(theme.px(metrics.header_height)),
                },
                padding: Rect {
                    left: LengthPercentage::length(theme.px(metrics.pad_left)),
                    right: LengthPercentage::length(theme.px(metrics.pad_right)),
                    top: LengthPercentage::length(0.0),
                    bottom: LengthPercentage::length(0.0),
                },
                ..Style::default()
            },
            Visual::Group,
            &cells,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build_row<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        metrics: &Metrics,
        shown: &[bool],
        index: usize,
        meta: RowMeta,
        selected: bool,
        cell_nodes: Vec<NodeId>,
        on_event: &(impl Fn(TableEvent) -> M + Clone + 'static),
    ) -> Result<NodeId, RenderError> {
        let row_key = table_row_key(ui, meta.id);
        let row_state = ui.state(row_key);
        let colors = &theme.colors;
        let bg = if selected {
            Some(colors.selected)
        } else if row_state.hovered {
            Some(colors.hover)
        } else {
            None
        };

        let mut children = Vec::with_capacity(self.columns.len() + 3);
        let on_select = on_event.clone();
        let check = Checkbox::new(selected, "")
            .size(metrics.check_side())
            .build_with(ui, theme, ("select", meta.id), move |modifiers| {
                on_select(TableEvent::ToggleRowSelect { index, modifiers })
            })?;
        children.push(fixed_slot(ui, theme, metrics.check_col, check)?);

        for (at, (col, node)) in self.columns.iter().zip(cell_nodes).enumerate() {
            if !shown[at] {
                continue;
            }
            let slot = column_slot(ui, theme, col, node)?;
            if self.editable_rows {
                let on_click = on_event.clone();
                let interact = Interact::new()
                    .on_click_with(move |modifiers| {
                        on_click(TableEvent::ClickRow { index, modifiers })
                    })
                    .on_double_click(on_event(TableEvent::DoubleClickRow {
                        index,
                        column: Some(at),
                    }));
                ui.interact(slot, row_key.child(("cell", at)), interact);
            }
            children.push(slot);
        }

        if self.enable_column {
            let local = ("switch", meta.id);
            let on_toggle = on_event(TableEvent::ToggleRowEnabled(index));
            let toggle = if metrics.mac {
                Switch::new(meta.enabled)
                    .mini()
                    .build(ui, theme, local, on_toggle)?
            } else {
                compact_switch(ui, theme, local, meta.enabled, on_toggle)?
            };
            children.push(fixed_slot(ui, theme, metrics.switch_col, toggle)?);
        }

        let action = if metrics.mac || self.editable_rows {
            icon_action(
                ui,
                theme,
                ("row-action", meta.id),
                Arc::new(DotsIcon),
                if metrics.mac { 22.0 } else { 28.0 },
                true,
                on_event(TableEvent::RowAction(index)),
            )?
        } else {
            let show = selected || row_state.hovered;
            icon_action(
                ui,
                theme,
                ("row-delete", meta.id),
                Arc::new(TrashIcon),
                28.0,
                show,
                on_event(TableEvent::DeleteRow(index)),
            )?
        };
        children.push(fixed_slot(ui, theme, metrics.action_col, action)?);

        let node = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::CENTER,
                flex_shrink: 0.0,
                gap: Size {
                    width: LengthPercentage::length(theme.px(metrics.col_gap)),
                    height: LengthPercentage::length(0.0),
                },
                size: Size {
                    width: Dimension::percent(1.0),
                    height: Dimension::length(theme.px(metrics.row_height)),
                },
                padding: Rect {
                    left: LengthPercentage::length(theme.px(metrics.pad_left)),
                    right: LengthPercentage::length(theme.px(metrics.pad_right)),
                    top: LengthPercentage::length(0.0),
                    bottom: LengthPercentage::length(0.0),
                },
                ..Style::default()
            },
            solid(bg, None, 0.0),
            &children,
        )?;
        let on_click = on_event.clone();
        let mut interact = Interact::new()
            .on_click_with(move |modifiers| on_click(TableEvent::ClickRow { index, modifiers }));
        if self.editable_rows {
            interact = interact.on_double_click(on_event(TableEvent::DoubleClickRow {
                index,
                column: None,
            }));
        }
        ui.interact(node, row_key, interact);
        Ok(node)
    }

    fn build_status_bar<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        metrics: &Metrics,
        on_event: &(impl Fn(TableEvent) -> M + Clone + 'static),
    ) -> Result<NodeId, RenderError> {
        let colors = &theme.colors;
        let font_size = theme.small;
        let mut items = Vec::new();
        if metrics.mac && self.selected_count > 0 && !self.notice_first {
            items.push(label(
                ui,
                theme,
                self.labels.selected_count,
                font_size,
                400,
                colors.secondary,
            )?);
            if self.enable_column {
                items.push(Link::new(self.labels.enable).points(font_size).build(
                    ui,
                    theme,
                    "status-enable",
                    on_event(TableEvent::BatchEnable(true)),
                )?);
                items.push(Link::new(self.labels.disable).points(font_size).build(
                    ui,
                    theme,
                    "status-disable",
                    on_event(TableEvent::BatchEnable(false)),
                )?);
            }
            items.push(danger_link(
                ui,
                theme,
                "status-delete",
                self.labels.delete,
                font_size,
                on_event(TableEvent::DeleteSelected),
            )?);
        } else {
            let line = match self.labels.notice {
                Some(notice) if !notice.is_empty() => {
                    format!(
                        "{}{}{notice}",
                        self.labels.status, self.labels.notice_separator
                    )
                }
                _ => self.labels.status.to_owned(),
            };
            // 太长时截短的是这句，后面的「撤销」一直看得见
            let style = theme.text(font_size, 400, colors.secondary).truncated();
            items.push(truncated(ui, style, &line)?);
            if self.undo_offered {
                items.push(Link::new(self.labels.undo).points(font_size).build(
                    ui,
                    theme,
                    "status-undo",
                    on_event(TableEvent::Undo),
                )?);
            }
        }
        ui.scene().node(
            Style {
                align_items: AlignItems::CENTER,
                flex_shrink: 0.0,
                min_size: Size {
                    width: LengthPercentageAuto::auto(),
                    height: LengthPercentageAuto::length(theme.px(if metrics.mac {
                        20.0
                    } else {
                        24.0
                    })),
                },
                padding: Rect {
                    left: LengthPercentage::length(theme.px(4.0)),
                    right: LengthPercentage::length(theme.px(4.0)),
                    top: LengthPercentage::length(0.0),
                    bottom: LengthPercentage::length(0.0),
                },
                ..row(theme, 8.0)
            },
            Visual::Group,
            &items,
        )
    }
}
