//! 控件：开关、分段选择、按钮、勾选框、步进框、滑块、下拉框、输入框、录键按钮、导航项、搜索框、统计图，以及设置页用的分组卡片、行、段落与对话框。
//!
//! 控件都是普通组件：在 [`crate::Ui`] 里建节点、登记交互，样子全由 [`WidgetTheme`] 给（颜色、圆角、字号、动效），
//! 引擎只带一套中性的缺省主题，品牌外观由使用方换一套主题传进来。尺寸写点，建树时乘主题里的倍数。
//!
//! 写法统一：`控件::new(…).可选设置(…).build(ui, theme, 本地名, 消息)`，本地名在当前作用域下派生稳定 key。

mod button;
mod caption;
mod chart;
mod check_mark;
mod checkbox;
mod chevron;
mod colors;
mod dialog;
mod download_row;
mod fields;
mod fluent;
mod group;
mod info;
mod key_recorder;
mod link;
mod mac;
mod menu;
mod nav_item;
mod paragraph;
mod parts;
mod popup_menu;
mod progress_bar;
mod scroll_area;
mod search_field;
mod segmented;
mod select;
mod selector_bar;
mod setting_row;
mod slider;
mod stepper;
mod suggestions;
mod switch;
mod table;
#[cfg(test)]
mod tests;
mod text_field;
mod theme;
mod toolbar;
mod tooltip;

pub use button::Button;
pub use caption::{
    CAPTION_BAR_HEIGHT, CAPTION_BUTTON_HEIGHT, CAPTION_BUTTON_WIDTH, caption_buttons,
};
pub use chart::{BarChart, Datum, Heatmap};
pub use checkbox::Checkbox;
pub use colors::WidgetColors;
pub use dialog::Dialog;
pub use download_row::{DownloadLabels, DownloadRow, DownloadState};
pub use fields::{FieldValue, field_points, fields};
pub use group::{Branch, group, group_branches, section_title};
pub use info::{info, info_with_link};
pub use key_recorder::KeyRecorder;
pub use link::Link;
pub use menu::Menu;
pub use nav_item::NavItem;
pub use paragraph::paragraph;
pub use popup_menu::PopupMenu;
pub use progress_bar::ProgressBar;
pub use scroll_area::ScrollArea;
pub use search_field::SearchField;
pub use segmented::Segmented;
pub use select::Select;
pub use selector_bar::SelectorBar;
pub use setting_row::SettingRow;
pub use slider::Slider;
pub use stepper::{Stepper, StepperActions};
pub use suggestions::{Suggestion, Suggestions};
pub use switch::Switch;
pub use table::{
    ColumnWidth, CommandBar, CommandBarLabels, DataTable, MAX_UNDO_STEPS, RowMeta, TableColumn,
    TableEvent, TableLabels, TableState, UndoStack, table_cell, table_row_key,
};
pub use text_field::{Edit, FieldActions, Flow, FlowTarget, TextEdit, TextField, TextFlow};
pub use theme::{Look, WidgetTheme};
pub use toolbar::toolbar;
pub use tooltip::tooltip;
