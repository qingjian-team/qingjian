//! 表格行里与状态行上的小控件：行尾图标钮、紧凑开关、红字链接。

use std::hash::Hash;
use std::sync::Arc;

use taffy::{Dimension, LengthPercentageAuto, NodeId, Position, Rect, Size, Style};
use tiny_skia::PathBuilder;

use super::super::WidgetTheme;
use super::super::parts::{centered, column, over, solid};
use crate::animation::Easing;
use crate::canvas::Canvas;
use crate::color::Color;
use crate::error::RenderError;
use crate::scene::{Icon, Visual};
use crate::ui::{Cursor, Interact, Ui};

/// 行尾「⋯」与垃圾桶图标。
#[derive(Debug, Clone, Copy)]
pub(super) struct DotsIcon;

impl Icon for DotsIcon {
    fn draw(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
        let cy = y + size * 0.5;
        let r = (size * 0.085).max(1.0);
        for factor in [0.24, 0.5, 0.76] {
            let cx = x + size * factor;
            if let Some(path) = PathBuilder::from_circle(cx, cy, r) {
                canvas.fill_path(&path, color, tiny_skia::BlendMode::SourceOver);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TrashIcon;

impl Icon for TrashIcon {
    fn draw(&self, canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
        let u = size / 16.0;
        let mut p = PathBuilder::new();
        p.move_to(x + 2.5 * u, y + 4.0 * u);
        p.line_to(x + 13.5 * u, y + 4.0 * u);
        p.move_to(x + 6.0 * u, y + 4.0 * u);
        p.line_to(x + 6.0 * u, y + 2.5 * u);
        p.line_to(x + 10.0 * u, y + 2.5 * u);
        p.line_to(x + 10.0 * u, y + 4.0 * u);
        p.move_to(x + 4.0 * u, y + 4.0 * u);
        p.line_to(x + 4.8 * u, y + 13.2 * u);
        p.line_to(x + 11.2 * u, y + 13.2 * u);
        p.line_to(x + 12.0 * u, y + 4.0 * u);
        p.move_to(x + 6.8 * u, y + 6.8 * u);
        p.line_to(x + 6.8 * u, y + 10.8 * u);
        p.move_to(x + 9.2 * u, y + 6.8 * u);
        p.line_to(x + 9.2 * u, y + 10.8 * u);
        if let Some(path) = p.finish() {
            canvas.stroke_outline(&path, (1.2 * u).max(1.0), color);
        }
    }
}

/// 表格行内紧凑开关（32 × 16 点），用于 Windows / Linux 的「启用」列。
pub(super) fn compact_switch<M: Clone + 'static>(
    ui: &mut Ui<M>,
    theme: &WidgetTheme,
    local: impl Hash,
    on: bool,
    on_toggle: M,
) -> Result<NodeId, RenderError> {
    let key = ui.key(local);
    let state = ui.state(key);
    let colors = &theme.colors;
    let (w, h, knob) = (theme.px(32.0), theme.px(16.0), theme.px(10.0));
    let pad = theme.px(3.0);
    let fill = if on {
        if state.hovered {
            over(colors.accent, Color::gray(255, 24))
        } else {
            colors.accent
        }
    } else if state.hovered {
        colors.hover
    } else {
        colors.well
    };
    let border = (!on).then_some((theme.px(1.0), colors.secondary));
    let thumb_color = if on {
        colors.on_accent
    } else {
        colors.secondary
    };
    let thumb = ui.scene().node(
        Style {
            position: Position::Absolute,
            size: Size {
                width: Dimension::length(knob),
                height: Dimension::length(knob),
            },
            inset: Rect {
                left: LengthPercentageAuto::length(if on { w - pad - knob } else { pad }),
                top: LengthPercentageAuto::length(pad),
                right: LengthPercentageAuto::auto(),
                bottom: LengthPercentageAuto::auto(),
            },
            ..Style::default()
        },
        solid(Some(thumb_color), None, knob / 2.0),
        &[],
    )?;
    ui.transition(thumb, key.child("knob"), theme.flip, Easing::EaseOut);
    let track = ui.scene().node(
        Style {
            size: Size {
                width: Dimension::length(w),
                height: Dimension::length(h),
            },
            flex_shrink: 0.0,
            ..Style::default()
        },
        solid(Some(fill), border, h / 2.0),
        &[thumb],
    )?;
    ui.anchor(track);
    ui.fade(track, key.child("track"), theme.hover, Easing::Ease);
    ui.interact(
        track,
        key,
        Interact::new()
            .on_click(on_toggle)
            .focusable()
            .cursor(Cursor::Pointer),
    );
    Ok(track)
}

pub(super) fn icon_action<M: Clone + 'static>(
    ui: &mut Ui<M>,
    theme: &WidgetTheme,
    local: impl Hash,
    icon: Arc<dyn Icon>,
    side: f32,
    visible: bool,
    on_click: M,
) -> Result<NodeId, RenderError> {
    let key = ui.key(local);
    let state = ui.state(key);
    let colors = &theme.colors;
    let fill = if state.pressed {
        Some(colors.pressed)
    } else if state.hovered {
        Some(colors.hover)
    } else {
        None
    };
    let glyph = theme.px(14.0);
    let icon_color = if visible || state.hovered {
        colors.secondary
    } else {
        colors.secondary.transparent()
    };
    let icon_node = ui.scene().node(
        centered(glyph, glyph),
        Visual::Icon {
            icon,
            size: glyph,
            color: icon_color,
        },
        &[],
    )?;
    let button = ui.scene().node(
        Style {
            flex_shrink: 0.0,
            ..centered(theme.px(side), theme.px(side))
        },
        solid(fill, None, theme.px(theme.radius)),
        &[icon_node],
    )?;
    ui.fade(button, key.child("btn"), theme.hover, Easing::Ease);
    ui.interact(
        button,
        key,
        Interact::new()
            .on_click(on_click)
            .focusable()
            .cursor(Cursor::Pointer),
    );
    Ok(button)
}

pub(super) fn danger_link<M: Clone + 'static>(
    ui: &mut Ui<M>,
    theme: &WidgetTheme,
    local: impl Hash,
    text: &str,
    points: f32,
    on_click: M,
) -> Result<NodeId, RenderError> {
    let key = ui.key(local);
    let color = theme.colors.danger;
    let node = ui.scene().node(
        Style {
            ..column(theme, 0.0)
        },
        Visual::Text {
            text: text.to_owned(),
            style: theme.text(points, 400, color),
        },
        &[],
    )?;
    ui.interact(
        node,
        key,
        Interact::new()
            .on_click(on_click)
            .focusable()
            .cursor(Cursor::Pointer),
    );
    Ok(node)
}
