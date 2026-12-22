//! 勾选框：方框加右边的文字，整块都能点；勾上时方框填强调色、画对勾。
//! 方框大小随外观：引擎缺省与 macOS 14 点，Fluent 20 点（WinUI CheckBox）。

use std::hash::Hash;
use std::sync::Arc;

use taffy::{NodeId, Style};

use super::WidgetTheme;
use super::check_mark::{CheckMark, DashMark};
use super::parts::{DISABLED_OPACITY, centered, focus_ring, label, over, row, solid};
use super::setting_row::spotlight;
use super::theme::Look;
use crate::animation::Easing;
use crate::error::RenderError;
use crate::scene::Visual;
use crate::ui::{Interact, Modifiers, Ui};

/// 方框边长、圆角、没勾时的边框粗细（点）。
fn metrics(look: Look) -> (f32, f32, f32) {
    match look {
        Look::Plain => (14.0, 4.0, 1.0),
        Look::Mac => (14.0, 3.5, 0.5),
        Look::Fluent => (20.0, 4.0, 1.0),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Checkbox<'a> {
    on: bool,

    mixed: bool,

    label: &'a str,

    disabled: bool,

    size: Option<f32>,
}

impl<'a> Checkbox<'a> {
    pub fn new(on: bool, label: &'a str) -> Self {
        Self {
            on,
            mixed: false,
            label,
            disabled: false,
            size: None,
        }
    }

    /// 半选态（部分选中 / 部分启用时画短横）。
    pub fn mixed(self, mixed: bool) -> Self {
        Self { mixed, ..self }
    }

    /// 指定方框边长（点），供表格等紧凑场景使用。
    pub fn size(self, points: f32) -> Self {
        Self {
            size: Some(points),
            ..self
        }
    }

    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    pub fn build<M: Clone + 'static>(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_toggle: M,
    ) -> Result<NodeId, RenderError> {
        self.build_with(ui, theme, local, move |_| on_toggle.clone())
    }

    /// 同 [`Self::build`]，消息按当时按着的修饰键定（列表里按住 Shift 连着勾）。
    pub fn build_with<M: Clone + 'static>(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_toggle: impl Fn(Modifiers) -> M + 'static,
    ) -> Result<NodeId, RenderError> {
        let key = ui.key(local);
        if !self.label.is_empty() {
            ui.searchable(key, (self.label, None), &[], &[]);
        }
        let state = ui.state(key);
        let colors = &theme.colors;
        let (default_side, radius, edge) = metrics(theme.look);
        let side = self.size.unwrap_or(default_side);
        let (side, radius, edge) = (theme.px(side), theme.px(radius), theme.px(edge).max(1.0));
        let filled = self.on || self.mixed;
        let mut marks = Vec::new();
        if self.mixed {
            marks.push(ui.scene().node(
                centered(side, side),
                Visual::Icon {
                    icon: Arc::new(DashMark),
                    size: side,
                    color: colors.on_accent,
                },
                &[],
            )?);
        } else if self.on {
            marks.push(ui.scene().node(
                centered(side, side),
                Visual::Icon {
                    icon: Arc::new(CheckMark),
                    size: side,
                    color: colors.on_accent,
                },
                &[],
            )?);
        }
        if state.focus_ring {
            marks.push(focus_ring(ui, theme, radius)?);
        }
        let hovered = state.hovered && !self.disabled;
        let (fill, border) = if filled {
            let fill = if hovered {
                over(colors.accent, crate::color::Color::gray(255, 30))
            } else {
                colors.accent
            };
            (fill, None)
        } else {
            let fill = if hovered {
                over(colors.surface, colors.hover)
            } else {
                colors.surface
            };
            (fill, Some((edge, colors.secondary)))
        };
        let square = ui.scene().node(
            centered(side, side),
            solid(Some(fill), border, radius),
            &marks,
        )?;
        ui.fade(square, key.child("box"), theme.hover, Easing::Ease);
        let node = if self.label.is_empty() {
            square
        } else {
            let spot = spotlight(ui, theme, key, (4.0, 6.0))?;
            let text = label(
                ui,
                theme,
                self.label,
                theme.font.size - 1.0,
                400,
                colors.text,
            )?;
            ui.scene().node(
                Style { ..row(theme, 8.0) },
                crate::scene::Visual::Group,
                &[spot, square, text],
            )?
        };
        if self.disabled {
            ui.scene().set_opacity(node, DISABLED_OPACITY);
        }
        ui.interact(
            node,
            key,
            Interact::new()
                .on_click_with(on_toggle)
                .focusable()
                .disabled(self.disabled),
        );
        Ok(node)
    }
}
