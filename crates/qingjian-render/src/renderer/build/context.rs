//! 实例化时的数据上下文：整帧，加上 `repeat` 展开中的那一项（候选，或状态条的一格）。显示条件（`when`）与绑定（`bind`）都在这里求值。
//!
//! 名字先在候选项里找，再在整帧里找；不认识的条件为假、不认识的绑定为空（节点不画）。

use super::cell::CellContext;
use super::row::RowContext;
use crate::frame::{Frame, Row, Tone};
use crate::renderer::StatusCell;

#[derive(Debug, Clone, Copy)]
pub(super) struct Context<'a> {
    /// 竖排倒序由各层纵向容器负责，避免直接展开的候选再倒一次。
    pub(super) reverse_vertical: bool,

    pub(super) frame: &'a Frame,

    /// 在 `repeat` 里时绑定的那一项。
    pub(super) row: Option<RowContext<'a>>,

    /// 状态条的格子（`repeat` 绑定 `cells`）；画候选窗口时为空。
    pub(super) cells: &'a [StatusCell],

    /// 在 `repeat` 里时绑定的那一格。
    pub(super) cell: Option<CellContext<'a>>,

    /// 在横排展开的矩阵里：格子不画逐项译文（见 `matrix.rs`）。
    pub(super) matrix: bool,
}

/// `name`（不带 `!`）是不是认得的条件名，候选项、状态条格子里才有的也算。主题写错时靠它查出来。
pub(crate) fn is_condition(name: &str) -> bool {
    let frame = Frame::default();
    let row = Row::default();
    let context = Context::new(&frame);
    context.with_row(&row, 0, 1).flag(name).is_some()
        || context
            .with_cell(&StatusCell::Gear, 0, 1)
            .flag(name)
            .is_some()
}

impl<'a> Context<'a> {
    pub(super) fn new(frame: &'a Frame) -> Self {
        Self {
            frame,
            reverse_vertical: false,
            row: None,
            cells: &[],
            cell: None,
            matrix: false,
        }
    }

    /// 状态条：整帧只用到输入状态，格子供 `repeat` 展开。
    pub(super) fn status(frame: &'a Frame, cells: &'a [StatusCell]) -> Self {
        Self {
            cells,
            ..Self::new(frame)
        }
    }

    /// 展开格子时每一格的上下文。
    pub(super) fn with_cell(self, cell: &'a StatusCell, index: usize, count: usize) -> Self {
        Self {
            cell: Some(CellContext { cell, index, count }),
            ..self
        }
    }

    /// 展开列表时每一项的上下文。
    pub(super) fn with_row(self, row: &'a Row, index: usize, count: usize) -> Self {
        Self {
            row: Some(RowContext { row, index, count }),
            ..self
        }
    }

    /// 矩阵格子里的上下文。
    pub(super) fn in_matrix(self) -> Self {
        Self {
            matrix: true,
            ..self
        }
    }

    /// `when` 求值：`a|b` 任一成立，`!a` 取反。
    pub(super) fn holds(&self, condition: &str) -> bool {
        condition.split('|').any(|term| {
            let term = term.trim();
            match term.strip_prefix('!') {
                Some(name) => !self.flag(name).unwrap_or(false),
                None => self.flag(term).unwrap_or(false),
            }
        })
    }

    /// 条件名现在成不成立；不认识的名字为 `None`。
    fn flag(&self, name: &str) -> Option<bool> {
        if let Some(CellContext { cell, index, count }) = self.cell {
            match name {
                "emphasized" => {
                    return Some(matches!(
                        cell,
                        StatusCell::Text {
                            emphasized: true,
                            ..
                        }
                    ));
                }
                "gear" => return Some(*cell == StatusCell::Gear),
                "first" => return Some(index == 0),
                "last" => return Some(index + 1 == count),
                _ => {}
            }
        }
        if let Some(RowContext { row, index, count }) = self.row {
            match name {
                "highlighted" => return Some(self.frame.highlighted == Some(index)),
                "cloud" => return Some(row.cloud),
                "annotation" => return Some(!self.matrix && !row.annotation.is_empty()),
                "code" => return Some(row.code.is_some()),
                // 矩阵里按列算：每行的第一格、最后一格
                "first" if self.matrix => return Some(index % self.frame.columns == 0),
                "last" if self.matrix => return Some((index + 1) % self.frame.columns == 0),
                "first" => return Some(index == 0),
                "last" => return Some(index + 1 == count),
                _ => {}
            }
        }
        let frame = self.frame;
        Some(match name {
            "preedit" => frame.preedit.is_some(),
            "trailing" => frame.trailing().is_some(),
            "trailing.cloud" => frame.trailing().is_some_and(|(_, cloud)| cloud),
            "page" => frame.footer.is_some(),
            "page.previous" => frame.previous_page,
            "page.next" => frame.next_page,
            "candidates" => !frame.rows.is_empty(),
            "annotations" => frame.rows.iter().any(|row| !row.annotation.is_empty()),
            // 仅在开启译文（keep_annotation_line）时固定预留译文槽位；关掉译文时
            // emoji / 符号等非高亮候选自带 reading，不应让未带注释的高亮项下方白占空行（#1369）。
            "annotation_slot" => frame.keep_annotation_line,
            "highlighted" => self.highlighted().is_some(),
            "highlighted.annotation" => self
                .highlighted()
                .is_some_and(|row| !row.annotation.is_empty()),
            "mode.english" => frame.mode.english,
            "mode.traditional" => frame.mode.traditional,
            "mode.full_width" => frame.mode.full_width,
            "mode.scheme" => !frame.mode.scheme.is_empty(),
            "mode.input" => !frame.mode.input.is_empty(),
            _ => return None,
        })
    }

    /// 状态条的格子要求按哪段文字留宽度（[`StatusCell::sized_for`]），只对绑定 `text` 的文字生效。
    pub(super) fn sized_for(&self, name: &str) -> &'a [String] {
        match self.cell {
            Some(CellContext {
                cell: StatusCell::Text { sized_for, .. },
                ..
            }) if name == "text" => sized_for,
            _ => &[],
        }
    }

    /// 文字绑定。
    pub(super) fn text(&self, name: &str) -> Option<&'a str> {
        if let Some(CellContext {
            cell: StatusCell::Text { text, .. },
            ..
        }) = self.cell
            && name == "text"
        {
            return Some(text);
        }
        if let Some(RowContext { row, .. }) = self.row {
            match name {
                "index" => return Some(&row.index),
                "text" => return Some(&row.text),
                "code" => return row.code.as_deref(),
                _ => {}
            }
        }
        match name {
            "page" => self.frame.footer.as_deref(),
            "trailing.text" => self.frame.trailing().map(|(text, _)| text),
            "mode.scheme" => Some(self.frame.mode.scheme.as_str()).filter(|s| !s.is_empty()),
            "mode.input" => Some(self.frame.mode.input.as_str()).filter(|s| !s.is_empty()),
            _ => None,
        }
    }

    /// 译文片段绑定。
    pub(super) fn annotation(&self, name: &str) -> Option<&'a [(String, Tone)]> {
        match (name, self.row) {
            ("annotation", Some(RowContext { row, .. })) if !self.matrix => Some(&row.annotation),
            ("highlighted.annotation", _) => self
                .highlighted()
                .map(|row| row.annotation.as_slice())
                .or_else(|| self.frame.keep_annotation_line.then_some(&[][..])),
            _ => None,
        }
    }

    /// 列表绑定。
    pub(super) fn list(&self, name: &str) -> Option<&'a [Row]> {
        (name == "candidates").then_some(self.frame.rows.as_slice())
    }

    fn highlighted(&self) -> Option<&'a Row> {
        self.frame.highlighted.and_then(|i| self.frame.rows.get(i))
    }
}

#[cfg(test)]
mod tests {
    use super::Context;
    use crate::frame::{Frame, Mode};

    #[test]
    fn mode_conditions_and_scheme_binding() {
        let frame = Frame {
            mode: Mode {
                english: true,
                traditional: false,
                full_width: true,
                scheme: "小鹤双拼".to_owned(),
                ..Mode::default()
            },
            ..Frame::default()
        };
        let ctx = Context::new(&frame);
        assert!(ctx.holds("mode.english") && !ctx.holds("!mode.english"));
        assert!(!ctx.holds("mode.traditional") && ctx.holds("mode.full_width"));
        assert!(ctx.holds("mode.scheme") && !Context::new(&Frame::default()).holds("mode.scheme"));
        assert_eq!(ctx.text("mode.scheme"), Some("小鹤双拼"));
        assert_eq!(Context::new(&Frame::default()).text("mode.scheme"), None);
    }
}
