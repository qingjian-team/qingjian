//! 加载时检查一遍引用（颜色变量、文字样式、组件）与条件名，有问题记警告；渲染时引用不到的退回缺省值、
//! 不认识的条件当不成立，不让整个主题失败。导入主题时条件名写错的直接拒绝（[`invalid_conditions`]）。

use super::file::node::{BorderSpec, FillSpec, NodeKind, NodeSpec};
use super::file::{ColorRef, ColorSpec, FontRef, ThemeFile};
use crate::renderer::is_condition;

/// 列出主题里引用不到的名字与不认识的条件。
pub(super) fn problems(file: &ThemeFile) -> Vec<String> {
    let checked = check(file);
    [checked.references, checked.conditions].concat()
}

/// 列出不认识的条件，每条带它写在哪。
pub(super) fn invalid_conditions(file: &ThemeFile) -> Vec<String> {
    check(file).conditions
}

fn check(file: &ThemeFile) -> Checker<'_> {
    let mut check = Checker {
        file,
        references: Vec::new(),
        conditions: Vec::new(),
    };
    for (name, component) in &file.components {
        check.node(component, &format!("components.{name}"));
    }
    check.node(&file.windows.vertical, "windows.vertical");
    check.node(&file.windows.horizontal, "windows.horizontal");
    check.node(&file.windows.strip, "windows.strip");
    for node in file.panel.decorations.nodes() {
        check.node(node, "panel.decorations");
    }
    for node in file.keyboard.decorations.nodes() {
        check.node(node, "keyboard.decorations");
    }
    let status = &file.status_bar;
    if let Some(root) = &status.root {
        check.node(root, "status_bar.root");
    }
    check.font(&status.font, "status_bar");
    for color in [
        &status.background,
        &status.separator,
        &status.normal,
        &status.emphasized,
        &status.gear,
    ] {
        check.color(color, "status_bar");
    }
    let panel = &file.panel;
    for font in [
        &panel.label_font,
        &panel.hint_font,
        &panel.item_font,
        &panel.wide_item_font,
    ] {
        check.font(font, "panel");
    }
    for fill in [&panel.background, &panel.pill_fill, &panel.highlight] {
        for color in fill.colors() {
            check.spec(color, "panel");
        }
    }
    let keyboard = &file.keyboard;
    for fill in [
        &keyboard.background,
        &keyboard.key_fill,
        &keyboard.pressed_fill,
        &keyboard.next_fill,
    ]
    .into_iter()
    .chain(&keyboard.dimmed_fill)
    {
        for color in fill.colors() {
            check.spec(color, "keyboard");
        }
    }
    for color in [
        &panel.text,
        &panel.label,
        &panel.hint,
        &panel.pill_text,
        &panel.underline_color,
        &panel.divider,
        &panel.close_fill,
        &panel.close_icon,
    ]
    .into_iter()
    .chain(&panel.highlight_text)
    {
        check.color(color, "panel");
    }
    check
}

struct Checker<'a> {
    file: &'a ThemeFile,

    references: Vec<String>,

    conditions: Vec<String>,
}

impl Checker<'_> {
    fn node(&mut self, node: &NodeSpec, path: &str) {
        if let Some(when) = &node.when {
            self.condition(when, path);
        }
        for effect in node.layout.effects.iter().flatten() {
            self.condition_of(&effect.shadow().color, path);
        }
        match &node.kind {
            NodeKind::Frame {
                fill,
                border,
                children,
                ..
            } => {
                for color in fill.iter().flat_map(FillSpec::colors) {
                    self.spec(color, path);
                }
                if let Some(border) = border {
                    self.spec(&border.color, path);
                }
                for (i, child) in children.iter().enumerate() {
                    self.node(child, &format!("{path}.children[{i}]"));
                }
            }
            NodeKind::Text {
                font,
                color,
                stroke,
                ..
            } => {
                self.font(font, path);
                self.spec(color, path);
                self.stroke(stroke.as_ref(), path);
            }
            NodeKind::Icon { color, .. } => self.spec(color, path),
            NodeKind::Preedit {
                font,
                typed,
                rest,
                struck,
                caret,
                stroke,
            } => {
                self.font(font, path);
                self.stroke(stroke.as_ref(), path);
                for color in [typed, rest, struck, &caret.color] {
                    self.spec(color, path);
                }
            }
            NodeKind::Annotation {
                font,
                gloss,
                fresh,
                faint,
                pos,
                separator,
                stroke,
                ..
            } => {
                self.font(font, path);
                self.stroke(stroke.as_ref(), path);
                for color in [gloss, fresh, faint]
                    .into_iter()
                    .chain(pos)
                    .chain(separator)
                {
                    self.spec(color, path);
                }
            }
            NodeKind::Use { component } | NodeKind::Repeat { component, .. } => {
                if !self.file.components.contains_key(component) {
                    self.references
                        .push(format!("{path}: unknown component {component:?}"));
                }
            }
        }
    }

    fn stroke(&mut self, stroke: Option<&BorderSpec>, path: &str) {
        if let Some(stroke) = stroke {
            self.spec(&stroke.color, path);
        }
    }

    /// `a|b` 里的每个名字（去掉 `!`）都要认得。
    fn condition(&mut self, condition: &str, path: &str) {
        let known = condition
            .split('|')
            .map(|term| term.trim().trim_start_matches('!'))
            .all(is_condition);
        if !known {
            self.conditions
                .push(format!("{path}: unknown condition {condition:?}"));
        }
    }

    fn condition_of(&mut self, spec: &ColorSpec, path: &str) {
        if let Some(condition) = spec.condition() {
            self.condition(condition, path);
        }
    }

    fn spec(&mut self, spec: &ColorSpec, path: &str) {
        self.condition_of(spec, path);
        for color in spec.refs() {
            self.color(color, path);
        }
    }

    fn color(&mut self, color: &ColorRef, path: &str) {
        if let ColorRef::Variable(name) = color
            && !self.file.variables.contains_key(name)
        {
            self.references
                .push(format!("{path}: unknown color variable @{name}"));
        }
    }

    fn font(&mut self, font: &FontRef, path: &str) {
        if let Some(font) = font.base()
            && !self.file.text.styles.contains_key(font)
        {
            self.references
                .push(format!("{path}: unknown text style {font:?}"));
        }
    }
}
