//! 步进框：显示数值，右边 − / + 两个小钮；整块拿焦点，↑↓ 也能调。数值的格式（单位、小数）由使用方定。
//! [`Look::Mac`] 是数值框右边上下叠着的一对小箭头（NSStepper）；[`Look::Fluent`] 是 NumberBox，上下钮在框里。
//! 默认只允许按钮与 ↑↓ 调节；需要允许点击直接键盘输入时，打开 [`Stepper::editable`] 并调用 [`Stepper::build_editable`]。

use std::hash::Hash;
use std::sync::Arc;

use taffy::{LengthPercentage, LengthPercentageAuto, NodeId, Position, Rect, Style};

use super::WidgetTheme;
use super::chevron::Chevron;
use super::parts::{
    DISABLED_OPACITY, centered, focus_ring, label, over, padding, row, size, solid,
};
use super::text_field::{Edit, TextEdit, TextField};
use super::theme::Look;
use crate::animation::Easing;
use crate::error::RenderError;
use crate::scene::Visual;
use crate::ui::{Interact, Key, KeyCode, Ui};

/// 数值框的最小宽度（点）。
const FIELD_WIDTH: f32 = 60.0;

/// macOS 紧凑步进框箭头宽度（点）。
const MAC_COMPACT_ARROWS: f32 = 15.0;

/// macOS 与输入框同高时的步进箭头宽度（点）。
const MAC_TALL_ARROWS: f32 = 18.0;

/// macOS 数值框与箭头的间距（点）。
const MAC_GAP: f32 = 6.0;

/// 可编辑步进框的回调消息。
#[derive(Debug, Clone)]
pub struct StepperActions<M> {
    pub decrease: M,
    pub increase: M,
    pub commit: Option<M>,
    pub cancel: Option<M>,
}

#[derive(Debug, Clone, Copy)]
pub struct Stepper<'a> {
    value: &'a str,

    /// 空着时显示的灰字（只读或可编辑空值时均生效）。
    placeholder: &'a str,

    /// 整体宽度（点）；`None` 按各平台默认宽度。
    width: Option<f32>,

    /// 到下限、上限时对应的钮不能点。
    can_decrease: bool,

    can_increase: bool,

    /// 是否允许点击输入框直接输入；关着时仅允许点箭头与 ↑↓ 步进。
    editable: bool,

    disabled: bool,
}

impl<'a> Stepper<'a> {
    pub fn new(value: &'a str) -> Self {
        Self {
            value,
            placeholder: "",
            width: None,
            can_decrease: true,
            can_increase: true,
            editable: false,
            disabled: false,
        }
    }

    /// 空着时显示的占位灰字。
    pub fn placeholder(self, placeholder: &'a str) -> Self {
        Self {
            placeholder,
            ..self
        }
    }

    /// 整体宽度（点），含步进箭头，便于与同排输入框对齐。
    pub fn width(self, points: f32) -> Self {
        Self {
            width: Some(points),
            ..self
        }
    }

    pub fn limits(self, can_decrease: bool, can_increase: bool) -> Self {
        Self {
            can_decrease,
            can_increase,
            ..self
        }
    }

    /// 是否允许点击框内直接键盘输入（默认 `false`）。
    pub fn editable(self, editable: bool) -> Self {
        Self { editable, ..self }
    }

    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    /// 只读步进框：显示 `value`，仅通过箭头钮与 ↑↓ 键调节。
    pub fn build<M: Clone + 'static>(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_decrease: M,
        on_increase: M,
    ) -> Result<NodeId, RenderError> {
        let key = ui.key(local);
        let pair = (on_decrease.clone(), on_increase.clone());
        let node = match theme.look {
            Look::Plain => self.plain(ui, theme, key, None, pair)?,
            Look::Mac => self.mac(ui, theme, key, None, pair)?,
            Look::Fluent => self.fluent(ui, theme, key, None, pair)?,
        };
        self.finish(ui, key, node, on_decrease, on_increase, None, false);
        Ok(node)
    }

    /// 支持切换「可输入 / 只读步进」的步进框：
    /// - [`Self::editable`]`(true)` 时点击框内可直接键盘输入，同时保留箭头钮与 ↑↓ 键步进；
    /// - [`Self::editable`]`(false)` 时退回只读步进样式（显示 `edit.text()` 或 `placeholder`），禁止键盘输入文字。
    pub fn build_editable<M: Clone + 'static>(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        edit: &TextEdit,
        on_edit: impl Fn(Edit) -> M + Clone + 'static,
        actions: StepperActions<M>,
    ) -> Result<NodeId, RenderError> {
        let key = ui.key(local);
        let pair = (actions.decrease.clone(), actions.increase.clone());
        if !self.editable {
            let readonly = Stepper {
                value: edit.text(),
                ..self
            };
            let node = match theme.look {
                Look::Plain => readonly.plain(ui, theme, key, None, pair)?,
                Look::Mac => readonly.mac(ui, theme, key, None, pair)?,
                Look::Fluent => readonly.fluent(ui, theme, key, None, pair)?,
            };
            readonly.finish(
                ui,
                key,
                node,
                actions.decrease,
                actions.increase,
                actions.cancel,
                false,
            );
            return Ok(node);
        }

        let input = self.build_input(
            ui,
            theme,
            key,
            edit,
            on_edit,
            actions.commit,
            actions.cancel.clone(),
        )?;
        let node = match theme.look {
            Look::Plain => self.plain(ui, theme, key, Some(input), pair)?,
            Look::Mac => self.mac(ui, theme, key, Some(input), pair)?,
            Look::Fluent => self.fluent(ui, theme, key, Some(input), pair)?,
        };
        self.finish(
            ui,
            key,
            node,
            actions.decrease,
            actions.increase,
            actions.cancel,
            true,
        );
        Ok(node)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_input<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        key: Key,
        edit: &TextEdit,
        on_edit: impl Fn(Edit) -> M + Clone + 'static,
        on_commit: Option<M>,
        on_cancel: Option<M>,
    ) -> Result<NodeId, RenderError> {
        let mut field = TextField::new(edit)
            .placeholder(self.placeholder)
            .disabled(self.disabled);
        match theme.look {
            Look::Fluent => {
                field = field.bare();
            }
            Look::Mac => {
                let width = self
                    .width
                    .map(|w| (w - MAC_TALL_ARROWS - MAC_GAP).max(44.0))
                    .unwrap_or(72.0);
                field = field.width(width);
            }
            Look::Plain => {
                let width = self
                    .width
                    .map(|w| (w - theme.control_height * 2.0 - 8.0).max(FIELD_WIDTH))
                    .unwrap_or(FIELD_WIDTH);
                field = field.width(width);
            }
        }
        field.build(ui, theme, (key, "input"), on_edit, on_commit, on_cancel)
    }

    #[allow(clippy::too_many_arguments)]
    fn finish<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        key: Key,
        node: NodeId,
        on_decrease: M,
        on_increase: M,
        on_cancel: Option<M>,
        has_input: bool,
    ) {
        if self.disabled {
            ui.scene().set_opacity(node, DISABLED_OPACITY);
        }
        let (down, up) = (
            self.can_decrease.then_some(on_decrease),
            self.can_increase.then_some(on_increase),
        );
        let mut interact = Interact::new()
            .disabled(self.disabled)
            .on_key(move |press| match press.key {
                KeyCode::ArrowDown => down.clone(),
                KeyCode::ArrowUp => up.clone(),
                KeyCode::Escape => on_cancel.clone(),
                _ => None,
            });
        // 可输入时焦点落在内部输入框，Tab 不多停一次；单行输入框未消费的 ↑↓ 会冒泡到这里
        if !has_input {
            interact = interact.focusable();
        }
        ui.interact(node, key, interact);
    }

    fn display_text(&self, theme: &WidgetTheme) -> (&str, crate::Color) {
        if self.value.is_empty() && !self.placeholder.is_empty() {
            (self.placeholder, theme.colors.secondary)
        } else {
            (self.value, theme.colors.text)
        }
    }

    /// 引擎缺省：数值框右边 − / + 两个钮。
    fn plain<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        key: Key,
        input: Option<NodeId>,
        (on_decrease, on_increase): (M, M),
    ) -> Result<NodeId, RenderError> {
        let state = ui.state(key);
        let colors = &theme.colors;
        let height = theme.px(theme.control_height);
        let radius = theme.px(theme.radius);

        let field = match input {
            Some(node) => node,
            None => {
                let (shown, color) = self.display_text(theme);
                let value = label(ui, theme, shown, theme.font.size - 1.0, 500, color)?;
                let mut field_children = vec![value];
                if state.focus_ring {
                    field_children.push(focus_ring(ui, theme, radius)?);
                }
                let width = self
                    .width
                    .map(|w| theme.px((w - theme.control_height * 2.0 - 8.0).max(FIELD_WIDTH)));
                ui.scene().node(
                    Style {
                        padding: padding(theme, 0.0, 10.0),
                        size: size(width, Some(height)),
                        min_size: taffy::Size {
                            width: LengthPercentageAuto::length(theme.px(FIELD_WIDTH)),
                            height: LengthPercentageAuto::auto(),
                        },
                        ..row(theme, 0.0)
                    },
                    solid(
                        Some(colors.surface),
                        Some((theme.px(1.0), colors.line)),
                        radius,
                    ),
                    &field_children,
                )?
            }
        };

        let mut buttons = Vec::new();
        for (name, glyph, enabled, message) in [
            ("decrease", "−", self.can_decrease, on_decrease.clone()),
            ("increase", "+", self.can_increase, on_increase.clone()),
        ] {
            let button_key = key.child(name);
            let button_state = ui.state(button_key);
            let active = enabled && !self.disabled;
            let fill = if active && button_state.pressed {
                over(colors.well, colors.pressed)
            } else if active && button_state.hovered {
                colors.well_hover
            } else {
                colors.well
            };
            let text = label(ui, theme, glyph, theme.font.size, 500, colors.text)?;
            let button = ui.scene().node(
                centered(height, height),
                solid(Some(fill), None, radius),
                &[text],
            )?;
            if !enabled {
                ui.scene().set_opacity(button, DISABLED_OPACITY);
            }
            ui.fade(button, button_key, theme.hover, Easing::Ease);
            ui.interact(
                button,
                button_key,
                Interact::new().on_click(message).disabled(!active),
            );
            buttons.push(button);
        }
        let mut children = vec![field];
        children.extend(buttons);
        ui.scene().node(row(theme, 4.0), Visual::Group, &children)
    }

    /// macOS：数值框右边上下叠着两个小箭头钮（NSStepper）。
    fn mac<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        key: Key,
        input: Option<NodeId>,
        (on_decrease, on_increase): (M, M),
    ) -> Result<NodeId, RenderError> {
        let state = ui.state(key);
        let colors = &theme.colors;
        let tall = input.is_some() || self.width.is_some();
        let height = theme.px(if tall { theme.control_height } else { 22.0 });
        let radius = theme.px(if tall { theme.radius } else { 5.0 });
        let arrow_width = if tall {
            MAC_TALL_ARROWS
        } else {
            MAC_COMPACT_ARROWS
        };
        let hairline = theme.px(0.5).max(1.0);
        let field = match input {
            Some(node) => node,
            None => {
                let (shown, color) = self.display_text(theme);
                let value = label(ui, theme, shown, theme.font.size, 400, color)?;
                let mut field_children = vec![value];
                if state.focus_ring {
                    field_children.push(focus_ring(ui, theme, radius)?);
                }
                let width = self
                    .width
                    .map(|w| theme.px((w - arrow_width - MAC_GAP).max(44.0)));
                ui.scene().node(
                    Style {
                        padding: padding(theme, 0.0, 8.0),
                        size: size(width, Some(height)),
                        min_size: taffy::Size {
                            width: LengthPercentageAuto::length(theme.px(44.0)),
                            height: LengthPercentageAuto::auto(),
                        },
                        justify_content: if tall {
                            taffy::JustifyContent::FLEX_START
                        } else {
                            taffy::JustifyContent::FLEX_END
                        },
                        ..row(theme, 0.0)
                    },
                    solid(Some(colors.surface), Some((hairline, colors.line)), radius),
                    &field_children,
                )?
            }
        };
        let shape = (theme.px(arrow_width), height / 2.0, 0.0);
        let up = self.arrow(
            ui,
            theme,
            (key.child("increase"), Chevron::Up),
            shape,
            (self.can_increase, on_increase),
        )?;
        let down = self.arrow(
            ui,
            theme,
            (key.child("decrease"), Chevron::Down),
            shape,
            (self.can_decrease, on_decrease),
        )?;
        let arrows = ui.scene().node(
            Style {
                flex_direction: taffy::FlexDirection::Column,
                flex_shrink: 0.0,
                ..Style::default()
            },
            solid(Some(colors.button), Some((hairline, colors.line)), radius),
            &[up, down],
        )?;
        ui.scene().set_clip(arrows, radius);
        ui.scene()
            .node(row(theme, MAC_GAP), Visual::Group, &[field, arrows])
    }

    /// Fluent：NumberBox，左边数值或输入框，上下钮在框里靠右。
    fn fluent<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        key: Key,
        input: Option<NodeId>,
        (on_decrease, on_increase): (M, M),
    ) -> Result<NodeId, RenderError> {
        let state = ui.state(key);
        let input_focused =
            input.is_some() && !self.disabled && ui.state(ui.key((key, "input"))).focused;
        let colors = &theme.colors;
        let radius = theme.px(theme.radius);
        let left = match input {
            Some(node) => node,
            None => {
                let (shown, color) = self.display_text(theme);
                ui.scene().node(
                    Style {
                        flex_grow: 1.0,
                        ..Style::default()
                    },
                    Visual::Text {
                        text: shown.to_owned(),
                        style: theme.text(theme.font.size, 400, color),
                    },
                    &[],
                )?
            }
        };
        let shape = (theme.px(26.0), theme.px(26.0), theme.px(3.0));
        let up = self.arrow(
            ui,
            theme,
            (key.child("increase"), Chevron::Up),
            shape,
            (self.can_increase, on_increase),
        )?;
        let down = self.arrow(
            ui,
            theme,
            (key.child("decrease"), Chevron::Down),
            shape,
            (self.can_decrease, on_decrease),
        )?;
        let mut children = vec![left, up, down];
        if input_focused {
            children.push(ui.scene().node(
                Style {
                    position: Position::Absolute,
                    inset: Rect {
                        left: LengthPercentageAuto::length(0.0),
                        right: LengthPercentageAuto::length(0.0),
                        bottom: LengthPercentageAuto::length(0.0),
                        top: LengthPercentageAuto::auto(),
                    },
                    size: size(None, Some(theme.px(2.0))),
                    ..Style::default()
                },
                solid(Some(colors.accent), None, 0.0),
                &[],
            )?);
        } else if state.focus_ring {
            children.push(focus_ring(ui, theme, radius)?);
        }
        let fill = if input.is_some() {
            if input_focused {
                colors.surface
            } else if state.hovered {
                over(colors.well, colors.hover)
            } else {
                colors.well
            }
        } else {
            colors.button
        };
        let node = ui.scene().node(
            Style {
                padding: Rect {
                    left: LengthPercentage::length(if input.is_some() {
                        0.0
                    } else {
                        theme.px(11.0)
                    }),
                    right: LengthPercentage::length(theme.px(3.0)),
                    top: LengthPercentage::length(0.0),
                    bottom: LengthPercentage::length(0.0),
                },
                size: size(
                    self.width.map(|w| theme.px(w)),
                    Some(theme.px(theme.control_height)),
                ),
                min_size: taffy::Size {
                    width: if self.width.is_some() {
                        LengthPercentageAuto::auto()
                    } else {
                        LengthPercentageAuto::length(theme.px(150.0))
                    },
                    height: LengthPercentageAuto::auto(),
                },
                flex_shrink: 0.0,
                ..row(theme, 0.0)
            },
            solid(Some(fill), Some((theme.px(1.0), colors.line)), radius),
            &children,
        )?;
        if input.is_some() {
            ui.scene().set_clip(node, radius);
        }
        Ok(node)
    }

    /// 一个箭头钮：`(宽, 高, 圆角)` 像素；到头时变淡、点了没反应。
    fn arrow<M: Clone + 'static>(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        (key, chevron): (Key, Chevron),
        (width, height, radius): (f32, f32, f32),
        (enabled, message): (bool, M),
    ) -> Result<NodeId, RenderError> {
        let colors = &theme.colors;
        let state = ui.state(key);
        let active = enabled && !self.disabled;
        let fill = (active && (state.hovered || state.pressed)).then_some(if state.pressed {
            colors.pressed
        } else {
            colors.hover
        });
        let glyph = theme.px(if theme.look == Look::Mac { 9.0 } else { 11.0 });
        let icon = ui.scene().node(
            centered(glyph, glyph),
            Visual::Icon {
                icon: Arc::new(chevron),
                size: glyph,
                color: colors.text,
            },
            &[],
        )?;
        let button =
            ui.scene()
                .node(centered(width, height), solid(fill, None, radius), &[icon])?;
        if !enabled {
            ui.scene().set_opacity(button, DISABLED_OPACITY);
        }
        ui.fade(button, key, theme.hover, Easing::Ease);
        ui.interact(
            button,
            key,
            Interact::new().on_click(message).disabled(!active),
        );
        Ok(button)
    }
}
