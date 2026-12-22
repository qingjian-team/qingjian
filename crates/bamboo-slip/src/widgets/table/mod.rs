//! 通用虚拟滚动数据表格：仅构建视口附近可见行（十万级条目流畅滚动），支持单选 / Shift 连续多选 / Ctrl·⌘ 点选 / 全选、
//! 键盘上下移与删除、macOS 与 Windows / Linux 两套布局，以及顶部批量命令栏与 50 步增量撤销栈。

mod build;
mod columns;
mod command_bar;
mod controls;
mod state;
#[cfg(test)]
mod tests;
mod undo;

pub use columns::{ColumnWidth, TableColumn};
pub use command_bar::{CommandBar, CommandBarLabels};
pub use state::TableState;
pub use undo::{MAX_UNDO_STEPS, UndoStack};

use taffy::NodeId;

use super::WidgetTheme;
use super::parts::truncated;
use crate::color::Color;
use crate::error::RenderError;
use crate::ui::{Key, Modifiers, Ui};

/// 可见行的元数据（由使用方按行下标提供）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowMeta {
    /// 跨帧稳定的行标识，用于选区跟踪与节点 key。
    pub id: u64,

    /// 启用态（有启用列时控制复选框 / 开关及未启用灰显）。
    pub enabled: bool,
}

impl RowMeta {
    pub const fn new(id: u64, enabled: bool) -> Self {
        Self { id, enabled }
    }
}

/// 表格产出的交互事件，由使用方转成自己的应用消息。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableEvent {
    /// 单击某一行（携带修饰键用于多选）。
    ClickRow { index: usize, modifiers: Modifiers },

    /// 勾选框切换单行选中；按着 Shift 是连着选。
    ToggleRowSelect { index: usize, modifiers: Modifiers },

    /// 表头勾选框切换全选 / 取消全选。
    ToggleSelectAll,

    /// 双击某一行（打开编辑或进入行内编辑）；`column` 是双击在第几列上（按传进来的列算），点在列间空隙时为 `None`。
    DoubleClickRow { index: usize, column: Option<usize> },

    /// 切换单行启用状态。
    ToggleRowEnabled(usize),

    /// 点击行尾「⋯」菜单按钮（参数为行下标）。
    RowAction(usize),

    /// 点击行尾直接删除按钮（只读行，Windows / Linux 垃圾桶图标）。
    DeleteRow(usize),

    /// 方向键上下移动选区。
    KeyStep { delta: i32, shift: bool },

    /// 快捷键全选（⌘A / Ctrl+A）。
    SelectAll,

    /// Esc 清除选区。
    ClearSelection,

    /// 回车打开当前唯一选中行。
    OpenSelected,

    /// Delete / Backspace 删除当前选中的全部行。
    DeleteSelected,

    /// 底部批量栏启用 / 停用选中行（macOS）。
    BatchEnable(bool),

    /// 点击撤销链接。
    Undo,
}

/// 表格使用的界面文案，全部由调用方传入。
#[derive(Debug, Clone, Copy)]
pub struct TableLabels<'a> {
    pub empty: &'a str,

    pub status: &'a str,

    pub notice: Option<&'a str>,

    pub notice_separator: &'a str,

    pub undo: &'a str,

    pub selected_count: &'a str,

    pub enable: &'a str,

    pub disable: &'a str,

    pub delete: &'a str,

    pub enable_column: &'a str,
}

/// 通用虚拟滚动数据表格构建器。
pub struct DataTable<'a> {
    pub(super) row_count: usize,

    pub(super) columns: &'a [TableColumn<'a>],

    pub(super) state: &'a TableState,

    pub(super) selected_count: usize,

    pub(super) labels: TableLabels<'a>,

    pub(super) enable_column: bool,

    /// 状态行先写提示，不换成批量操作。
    pub(super) notice_first: bool,

    pub(super) editable_rows: bool,

    pub(super) undo_offered: bool,

    pub(super) min_rows: usize,

    /// 表格多宽（点）；不给就不藏列。
    pub(super) width: Option<f32>,
}

impl<'a> DataTable<'a> {
    pub fn new(
        row_count: usize,
        columns: &'a [TableColumn<'a>],
        state: &'a TableState,
        selected_count: usize,
        labels: TableLabels<'a>,
    ) -> Self {
        Self {
            row_count,
            columns,
            state,
            selected_count,
            labels,
            enable_column: false,
            notice_first: false,
            editable_rows: true,
            undo_offered: false,
            min_rows: 8,
            width: None,
        }
    }

    /// 加上「启用」列：每行右侧一个开关。
    pub fn enable_column(self) -> Self {
        Self {
            enable_column: true,
            ..self
        }
    }

    /// 有选中行时也先显示提示（正在编辑的那一行存不了，要说原因）；macOS 的状态行平时换成批量操作。
    pub fn notice_first(self, first: bool) -> Self {
        Self {
            notice_first: first,
            ..self
        }
    }

    /// 行是否可编辑：可编辑时行尾是「⋯」菜单，否则 Windows / Linux 显示悬停/选中垃圾桶按钮。
    pub fn editable_rows(self, editable: bool) -> Self {
        Self {
            editable_rows: editable,
            ..self
        }
    }

    /// 是否在状态行尾部显示「撤销」链接。
    pub fn undo_offered(self, offered: bool) -> Self {
        Self {
            undo_offered: offered,
            ..self
        }
    }

    /// 表格多宽（点）：窄得放不下时按 [`TableColumn::hide_order`] 藏次要列。
    pub fn width(self, points: f32) -> Self {
        Self {
            width: Some(points),
            ..self
        }
    }

    /// 视口最小保留行数（窗口很矮时仍保证至少可见这么多行）。
    pub fn min_rows(self, rows: usize) -> Self {
        Self {
            min_rows: rows,
            ..self
        }
    }
}

/// 表格作用域里 `id` 那一行的 key：行内的几个输入框拿它当同一组，见 [`crate::Interact::blur_scope`]。
pub fn table_row_key<M>(ui: &Ui<M>, id: u64) -> Key {
    ui.key(("row", id))
}

/// 构造单个单行省略文字单元格：列放不下时截短并补「…」。
pub fn table_cell<M>(
    ui: &mut Ui<M>,
    theme: &WidgetTheme,
    text: &str,
    secondary: bool,
    dimmed: bool,
) -> Result<NodeId, RenderError> {
    let colors = &theme.colors;
    let base = if secondary {
        colors.secondary
    } else {
        colors.text
    };
    let color = if dimmed {
        Color {
            a: ((u16::from(base.a) * 45) / 100) as u8,
            ..base
        }
    } else {
        base
    };
    let size = if secondary {
        theme.small
    } else {
        theme.font.size
    };
    truncated(ui, theme.text(size, 400, color).truncated(), text)
}
