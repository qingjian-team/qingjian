//! 输入框（单行或多行）：文字、光标、选区与输入法的组字都画出来，编辑交给使用方保存的 [`TextEdit`]。
//!
//! 光标与选区不用量字宽：文字按 [`tokens`] 切成一个个单位横排，光标是单位之间的一条竖线，由布局摆位置；
//! 点击也靠这些单位：点中哪个单位、点在它的哪一侧，光标就落到哪（行尾后面的空白落到行尾，最后一行下面落到末尾）。
//! 单行：文字比框长时框里裁掉；正在编辑、光标在末尾时整行靠右，打字时总能看到最后几个字，没拿焦点时从开头显示。
//! 多行：按框宽折行；设了最多几行时超出的裁掉，内容上移到能看见光标那一行。

mod actions;
mod edit;
mod flow;
#[cfg(test)]
mod tests;

use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;

use taffy::{
    AlignItems, Dimension, FlexDirection, JustifyContent, LengthPercentageAuto, NodeId, Position,
    Rect, Size, Style,
};

use super::WidgetColors;
use super::WidgetTheme;
use super::parts::{DISABLED_OPACITY, centered, over, padding, row, size, solid};
use crate::animation::Easing;
use crate::color::Color;
use crate::error::RenderError;
use crate::scene::{Icon, Visual};
use crate::text::TextStyle;
use crate::ui::{Interact, Key, KeyCode, Ui};

pub use actions::FieldActions;
pub use edit::{Edit, TextEdit};
pub use flow::{Flow, FlowTarget, TextFlow};

/// 多行框上下的留白（点）。
const MULTILINE_PADDING: f32 = 6.0;

/// 多行框里一段连着的 ASCII 最多几个字符一个折行单位：网址这类没有空格的长串也能折开。
const MAX_WORD: usize = 16;

/// 文字选区底色的不透明度。控件的 `selected` 是整行选中的淡底，文字选区用看不出来，改压强调色的半透明底。
const SELECTION_ALPHA: u8 = 128;

/// 文字选区的底：强调色半透明，浅色与深色主题下都能看清。
pub(super) fn selection_fill(colors: &WidgetColors) -> Color {
    Color::rgba(
        colors.accent.r,
        colors.accent.g,
        colors.accent.b,
        SELECTION_ALPHA,
    )
}

/// 右键时按指针位置给使用方的菜单消息。
type ContextMenu<M> = Box<dyn Fn((f32, f32)) -> M>;

pub struct TextField<'a, M> {
    edit: &'a TextEdit,

    placeholder: &'a str,

    /// 密文：显示成圆点，不能复制、剪切。
    secret: bool,

    /// 宽度（点）；`None` 撑满父节点给的宽度。
    width: Option<f32>,

    /// 文字前面的图标（搜索框的放大镜）。
    icon: Option<Arc<dyn Icon>>,

    /// 浅底无边框的样子（搜索框），拿到焦点时才描边。
    filled: bool,

    /// 胶囊形圆角（Windows 11 标题栏正中的搜索框）。
    pill: bool,

    /// 裸输入区：不画自己的底色、边框与聚焦下划线，交给外层复合控件（如 Fluent 步进框）统一绘制。
    bare: bool,

    /// 多行时至少显示几行高（字多了往下长）。
    rows: usize,

    /// 多行时最多显示几行高；`None` 不设上限。
    max_rows: Option<usize>,

    disabled: bool,

    autofocus: Option<u64>,

    blur_scope: Option<Key>,

    /// 右键按下时交给使用方打开菜单（指针在根坐标里的位置）；`None` 不响应右键。
    context_menu: Option<ContextMenu<M>>,
}

impl<'a, M: Clone + 'static> TextField<'a, M> {
    pub fn new(edit: &'a TextEdit) -> Self {
        Self {
            edit,
            placeholder: "",
            secret: false,
            width: Some(240.0),
            icon: None,
            filled: false,
            pill: false,
            bare: false,
            rows: 3,
            max_rows: None,
            disabled: false,
            autofocus: None,
            blur_scope: None,
            context_menu: None,
        }
    }

    /// 见 [`Interact::autofocus`]。
    pub fn autofocus(self) -> Self {
        Self {
            autofocus: Some(0),
            ..self
        }
    }

    /// 见 [`Interact::autofocus_at`]。
    pub fn autofocus_at(self, epoch: Option<u64>) -> Self {
        Self {
            autofocus: epoch,
            ..self
        }
    }

    /// 见 [`Interact::blur_scope`]。
    pub fn blur_scope(self, scope: Key) -> Self {
        Self {
            blur_scope: Some(scope),
            ..self
        }
    }

    /// 空着时显示的灰字。
    pub fn placeholder(self, placeholder: &'a str) -> Self {
        Self {
            placeholder,
            ..self
        }
    }

    pub fn secret(self, secret: bool) -> Self {
        Self { secret, ..self }
    }

    pub fn width(self, points: f32) -> Self {
        Self {
            width: Some(points),
            ..self
        }
    }

    /// 撑满父节点给的宽度。
    pub fn stretch(self) -> Self {
        Self {
            width: None,
            ..self
        }
    }

    pub fn icon(self, icon: Arc<dyn Icon>) -> Self {
        Self {
            icon: Some(icon),
            ..self
        }
    }

    /// 浅底无边框（搜索框），拿到焦点时才描边。
    pub fn filled(self) -> Self {
        Self {
            filled: true,
            ..self
        }
    }

    /// 胶囊形圆角（半圆两端，标题栏搜索框用）。
    pub fn pill(self) -> Self {
        Self { pill: true, ..self }
    }

    /// 裸输入区：外层复合控件自己负责边框与聚焦样式。
    pub(crate) fn bare(self) -> Self {
        Self {
            bare: true,
            width: None,
            ..self
        }
    }

    /// 多行（编辑状态要是 [`TextEdit::multiline`]）至少几行高。
    pub fn rows(self, rows: usize) -> Self {
        Self { rows, ..self }
    }

    /// 多行最多几行高：再多时框里只显示光标附近的几行，免得长文字把框撑得比窗口还高。
    pub fn max_rows(self, rows: usize) -> Self {
        Self {
            max_rows: Some(rows),
            ..self
        }
    }

    pub fn disabled(self, disabled: bool) -> Self {
        Self { disabled, ..self }
    }

    /// 右键点进输入框时产出一个消息，使用方拿指针位置弹出菜单；`None` 时没有右键行为。
    pub fn context_menu(self, handler: impl Fn((f32, f32)) -> M + 'static) -> Self {
        let handler: ContextMenu<M> = Box::new(handler);
        Self {
            context_menu: Some(handler),
            ..self
        }
    }

    /// `on_edit` 收每次编辑；回车（单行时）与失去焦点产出 `on_commit`（使用方此时保存，不需要时给 `None`）；
    /// 有 `on_cancel` 时 Esc 产出它（使用方把编辑状态换回保存的值），没有时 Esc 照常往上冒。
    pub fn build(
        self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_edit: impl Fn(Edit) -> M + Clone + 'static,
        on_commit: Option<M>,
        on_cancel: Option<M>,
    ) -> Result<NodeId, RenderError> {
        let actions = FieldActions {
            enter: on_commit.clone(),
            leave: on_commit,
            cancel: on_cancel,
        };
        self.build_with(ui, theme, local, on_edit, actions)
    }

    /// 同 [`Self::build`]，回车与失去焦点分开给。
    pub fn build_with(
        mut self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        local: impl Hash,
        on_edit: impl Fn(Edit) -> M + Clone + 'static,
        actions: FieldActions<M>,
    ) -> Result<NodeId, RenderError> {
        let key = ui.key(local);
        let context_menu = self.context_menu.take();
        let state = ui.state(key);
        let colors = &theme.colors;
        let focused = state.focused && !self.disabled;
        // 右键菜单开着时焦点暂存在这里：不画光标、键盘也到不了这里，但选中的文字要接着显示
        let selection_visible = (state.focused || state.focus_held) && !self.disabled;
        let multiline = self.edit.is_multiline();
        let lines = self.lines(ui, theme, focused, selection_visible, key, &on_edit)?;
        // 多行限了高：光标那一行跑到框下面时，按上一帧量出的位置把内容往上推到正好露出它
        let lifted = match (
            ui.rect(key.child("caret")),
            ui.rect(key.child("line")),
            ui.rect(key.child("view")),
        ) {
            (Some(caret), Some(content), Some(view))
                if multiline && focused && self.max_rows.is_some() =>
            {
                let line_height = self.style(theme, colors.text).line_height;
                let bottom = caret.1 - content.1 + (caret.3 + line_height) / 2.0;
                (bottom - view.3).max(0.0)
            }
            _ => 0.0,
        };
        let content = ui.scene().node(
            Style {
                flex_direction: FlexDirection::Column,
                flex_shrink: 0.0,
                margin: Rect {
                    top: LengthPercentageAuto::length(-lifted),
                    ..Rect::zero()
                },
                ..Style::default()
            },
            Visual::Group,
            &lines,
        )?;
        // 单行：正在编辑、光标在末尾、字又比框长时靠右；上一帧量出来的宽度够用，差一帧只在刚好超出的那个字上
        let overflowing = match (ui.rect(key.child("line")), ui.rect(key.child("view"))) {
            (Some(line), Some(view)) => line.2 > view.2,
            _ => false,
        };
        let at_end = self.edit.caret() == self.edit.text().len();
        ui.interact(content, key.child("line"), Interact::new());
        let view = ui.scene().node(
            Style {
                flex_grow: 1.0,
                min_size: Size {
                    width: LengthPercentageAuto::length(0.0),
                    height: LengthPercentageAuto::auto(),
                },
                flex_direction: if multiline {
                    FlexDirection::Column
                } else {
                    FlexDirection::Row
                },
                justify_content: if !multiline && focused && overflowing && at_end {
                    JustifyContent::FLEX_END
                } else {
                    JustifyContent::FLEX_START
                },
                // 多行的内容拉满框宽，才有宽度可折行
                align_items: if multiline {
                    AlignItems::STRETCH
                } else {
                    AlignItems::CENTER
                },
                ..Style::default()
            },
            Visual::Group,
            &[content],
        )?;
        ui.scene().set_clip(view, 0.0);
        let mut interact = Interact::new();
        if !self.disabled {
            let on_edit = on_edit.clone();
            let end = self.edit.text().len();
            interact = interact.on_drag_over(move |drag| {
                Some(on_edit(if drag.started {
                    Edit::Caret(end)
                } else {
                    Edit::SelectTo(end)
                }))
            });
        }
        ui.interact(view, key.child("view"), interact);
        let line_height = self.style(theme, colors.text).line_height;
        let tall =
            |rows: usize| rows.max(1) as f32 * line_height + theme.px(MULTILINE_PADDING * 2.0);
        let (height, min_height, vertical) = if multiline {
            (None, tall(self.rows), MULTILINE_PADDING)
        } else if self.pill {
            (Some(theme.px(theme.control_height + 2.0)), 0.0, 0.0)
        } else if self.filled {
            let extra = if theme.input_underline { 0.0 } else { 4.0 };
            (Some(theme.px(theme.control_height + extra)), 0.0, 0.0)
        } else {
            (Some(theme.px(theme.control_height)), 0.0, 0.0)
        };
        let max_height = match self.max_rows {
            Some(rows) if multiline => LengthPercentageAuto::length(tall(rows.max(self.rows))),
            _ => LengthPercentageAuto::auto(),
        };
        let radius = if self.pill {
            height.map_or_else(|| theme.px(theme.control_height / 2.0), |h| h / 2.0)
        } else if self.filled && !theme.input_underline {
            theme.px(theme.radius + 1.0)
        } else {
            theme.px(theme.radius)
        };
        let underline = theme.input_underline && !self.bare;
        let paint = if self.bare {
            Visual::Group
        } else if self.pill {
            let fill = if focused {
                colors.surface
            } else if state.hovered {
                over(colors.surface, colors.hover)
            } else {
                colors.surface
            };
            let border = if !underline && focused {
                Some((theme.px(1.5), colors.accent))
            } else {
                Some((theme.px(1.0), colors.line))
            };
            solid(Some(fill), border, radius)
        } else if underline {
            let fill = if focused {
                colors.surface
            } else if state.hovered {
                over(colors.button, colors.hover)
            } else {
                colors.button
            };
            solid(Some(fill), Some((theme.px(1.0), colors.line)), radius)
        } else if self.filled {
            let fill = if state.hovered && !focused {
                over(colors.well, colors.hover)
            } else {
                colors.well
            };
            let border = focused.then(|| (theme.px(1.5), colors.accent));
            solid(Some(fill), border, radius)
        } else {
            let border = if focused { colors.accent } else { colors.line };
            solid(
                Some(colors.surface),
                Some((theme.px(if focused { 1.5 } else { 1.0 }), border)),
                radius,
            )
        };
        let mut children = Vec::new();
        if let Some(icon) = self.icon.clone() {
            let side = theme.px(13.0);
            children.push(ui.scene().node(
                centered(side, side),
                Visual::Icon {
                    icon,
                    size: side,
                    color: colors.secondary,
                },
                &[],
            )?);
        }
        children.push(view);
        if underline && focused {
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
        }
        let horizontal = if self.bare {
            4.0
        } else if self.pill {
            14.0
        } else if self.filled {
            9.0
        } else {
            8.0
        };
        let node = ui.scene().node(
            Style {
                padding: if self.bare {
                    Rect {
                        left: taffy::LengthPercentage::length(theme.px(11.0)),
                        right: taffy::LengthPercentage::length(theme.px(4.0)),
                        top: taffy::LengthPercentage::length(0.0),
                        bottom: taffy::LengthPercentage::length(0.0),
                    }
                } else {
                    padding(theme, vertical, horizontal)
                },
                size: Size {
                    width: match self.width {
                        Some(width) => Dimension::length(theme.px(width)),
                        None if self.bare => Dimension::auto(),
                        None => Dimension::percent(1.0),
                    },
                    height: height.map_or(Dimension::auto(), Dimension::length),
                },
                min_size: Size {
                    width: if self.bare || self.width.is_none() {
                        LengthPercentageAuto::length(0.0)
                    } else {
                        LengthPercentageAuto::auto()
                    },
                    height: LengthPercentageAuto::length(min_height),
                },
                max_size: Size {
                    width: LengthPercentageAuto::auto(),
                    height: max_height,
                },
                flex_grow: if self.bare { 1.0 } else { 0.0 },
                flex_shrink: if self.bare { 1.0 } else { 0.0 },
                align_items: if multiline {
                    AlignItems::STRETCH
                } else {
                    AlignItems::CENTER
                },
                ..row(theme, if self.pill { 9.0 } else { 7.0 })
            },
            paint,
            &children,
        )?;
        if !self.bare {
            ui.fade(node, key, theme.hover, Easing::Ease);
        }
        if underline || self.pill {
            ui.scene().set_clip(node, radius);
        }
        if self.disabled {
            ui.scene().set_opacity(node, DISABLED_OPACITY);
        }
        let secret = self.secret;
        let editing = on_edit.clone();
        let FieldActions {
            enter,
            leave,
            cancel,
        } = actions;
        let mut interact = Interact::new()
            .secret(secret)
            .autofocus_at(self.autofocus)
            .on_text(move |input| Some(on_edit(Edit::Text(input.clone()))))
            .on_key(move |press| {
                let command = press.modifiers.command;
                match &press.key {
                    KeyCode::Enter if multiline => Some(editing(Edit::Key(press.clone()))),
                    KeyCode::Enter => enter.clone(),
                    KeyCode::Escape => cancel.clone(),
                    KeyCode::ArrowUp | KeyCode::ArrowDown if multiline => {
                        Some(editing(Edit::Key(press.clone())))
                    }
                    KeyCode::ArrowLeft
                    | KeyCode::ArrowRight
                    | KeyCode::Home
                    | KeyCode::End
                    | KeyCode::Backspace
                    | KeyCode::Delete => Some(editing(Edit::Key(press.clone()))),
                    KeyCode::Character(text)
                        if command
                            && (text == "a" || (!secret && (text == "c" || text == "x"))) =>
                    {
                        Some(editing(Edit::Key(press.clone())))
                    }
                    _ => None,
                }
            })
            .disabled(self.disabled);
        if let Some(leave) = leave {
            interact = interact.on_blur(leave);
        }
        if let Some(scope) = self.blur_scope {
            interact = interact.blur_scope(scope);
        }
        if let Some(handler) = context_menu {
            interact = interact.on_secondary(handler);
        }
        ui.interact(node, key, interact);
        Ok(node)
    }

    fn style(&self, theme: &WidgetTheme, color: Color) -> TextStyle {
        theme.text(theme.font.size - 1.0, 400, color)
    }

    /// 正文各行，排法在 [`TextFlow`]；光标登记成 `key` 下的 `caret`（限高时按它挪内容），单位与行尾接点击。
    fn lines(
        &self,
        ui: &mut Ui<M>,
        theme: &WidgetTheme,
        focused: bool,
        selection_visible: bool,
        key: Key,
        on_edit: &(impl Fn(Edit) -> M + Clone + 'static),
    ) -> Result<Vec<NodeId>, RenderError> {
        let colors = &theme.colors;
        // 熄灭的半拍只换透明色，不拿掉节点：文字不跟着挪
        let caret_color = if ui.caret_visible() {
            colors.accent
        } else {
            colors.accent.transparent()
        };
        let flow = TextFlow {
            text: self.edit.text(),
            preedit: self.edit.preedit(),
            caret: self.edit.caret(),
            // 没拿焦点时不显示选区：同一行的几格一起全选好，走到哪格才看见哪格选中；
            // 右键菜单开着时焦点暂存在这里，选区仍要画出来
            selection: if selection_visible {
                self.edit.selection()
            } else {
                0..0
            },
            placeholder: self.placeholder,
            multiline: self.edit.is_multiline(),
            focused,
            secret: self.secret,
            style: self.style(theme, colors.text),
            placeholder_style: self.style(theme, colors.secondary),
            caret_bar: (theme.px(1.5), theme.px(16.0), caret_color),
            selection_paint: solid(Some(selection_fill(colors)), None, theme.px(2.0)),
        }
        .build(ui.scene())?;
        for target in flow.targets {
            match target {
                FlowTarget::Caret(node) => {
                    ui.interact(node, key.child("caret"), Interact::new());
                }
                _ if self.disabled => {}
                FlowTarget::Token { node, bounds } => {
                    let on_edit = on_edit.clone();
                    ui.interact(
                        node,
                        key.child(("at", bounds[0])),
                        Interact::new().on_drag_over(move |drag| {
                            let at = FlowTarget::caret_at(&bounds, drag.fraction);
                            Some(on_edit(if drag.started {
                                Edit::Caret(at)
                            } else {
                                Edit::SelectTo(at)
                            }))
                        }),
                    );
                }
                // 点在这一行的空白处（行尾后面）：光标到行尾
                FlowTarget::LineEnd { node, start, end } => {
                    let on_edit = on_edit.clone();
                    ui.interact(
                        node,
                        key.child(("line-end", start)),
                        Interact::new().on_drag_over(move |drag| {
                            Some(on_edit(if drag.started {
                                Edit::Caret(end)
                            } else {
                                Edit::SelectTo(end)
                            }))
                        }),
                    );
                }
            }
        }
        Ok(flow.lines)
    }
}

/// 排版与点击的单位（字节范围）：一个非 ASCII 字符，或一段连着的 ASCII（最多 [`MAX_WORD`] 个字符）；
/// 后面跟着的空白归它，空白不会折到下一排的开头。组合用的字符（附加符号、变体选择符、肤色、零宽连接符
/// 和它后面那个字、国旗的第二个区域符号）跟着前一个字，不然 emoji 组合与带附加符号的字会被拆开画。
fn tokens(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut word = 0;
    let mut spaced = false;
    let mut wide = false;
    let mut joined = false;
    let mut flag = false;
    for (i, c) in text.char_indices() {
        let attached = joined || extends(c) || (flag && is_regional(c));
        if i > start
            && !attached
            && !c.is_whitespace()
            && (spaced || wide || !c.is_ascii() || word >= MAX_WORD)
        {
            out.push(start..i);
            (start, word, spaced, wide) = (i, 0, false, false);
        }
        joined = c == '\u{200D}';
        // 区域符号两个一对：配成一面旗以后，下一个区域符号另起
        flag = is_regional(c) && !(flag && attached);
        if c.is_whitespace() {
            spaced = true;
        } else if c.is_ascii() {
            word += 1;
        } else {
            wide = true;
        }
    }
    if start < text.len() {
        out.push(start..text.len());
    }
    out
}

/// 跟在前一个字上、自己不单独成字的字符。
fn extends(c: char) -> bool {
    matches!(
        c,
        '\u{0300}'..='\u{036F}'
            | '\u{1AB0}'..='\u{1AFF}'
            | '\u{1DC0}'..='\u{1DFF}'
            | '\u{200D}'
            | '\u{20D0}'..='\u{20FF}'
            | '\u{FE00}'..='\u{FE0F}'
            | '\u{FE20}'..='\u{FE2F}'
            | '\u{1F3FB}'..='\u{1F3FF}'
            | '\u{E0020}'..='\u{E007F}'
            | '\u{E0100}'..='\u{E01EF}'
    )
}

/// 区域指示符：两个拼成一面国旗。
fn is_regional(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}
