//! 自绘 UI 引擎：场景树（taffy 布局 + 每个节点画什么）→ 位图，各平台只负责把位图贴到窗口上。
//!
//! 栅格用 tiny-skia（纯 CPU），文字用 cosmic-text（fontdb 选字体 + 整形 + swash 栅格，带回退链与彩色 emoji）。
//! 字体不扫系统目录，按平台清单只加载界面字体、中文、日文、emoji 几个文件（[`FontLibrary`]）。
//! 场景树里一律是像素，点数由使用方乘好倍数；输出是预乘 alpha 的 RGBA 位图（[`Painted`]）。

mod animation;
mod app;
mod appearance;
mod backdrop;
mod canvas;
mod color;
mod error;
mod fonts;
#[cfg(feature = "host")]
mod host;
mod scene;
mod shadow;
mod stage;
mod svg_image;
mod text;
mod ui;
mod widgets;

pub use animation::{Easing, Keyframe, Keyframes};
pub use app::{App, Runner, Waker, WindowCommand};
pub use appearance::Accent;
pub use backdrop::Backdrop;
pub use canvas::{Canvas, DirtyRect};
pub use color::Color;
pub use error::RenderError;
/// Windows 的字体登记：按字族名找文件、列字族名。
#[cfg(target_os = "windows")]
pub use fonts::directwrite as system_fonts;
pub use fonts::{FontLibrary, UiFont};
#[cfg(feature = "host")]
pub use host::{
    HostError, ParentWindow, TITLEBAR, WindowOptions, clipboard_text, run as run_window,
    set_clipboard,
};
pub use scene::{BoxPaint, Effect, EffectKind, Fill, Icon, NineSlice, Scene, SliceRepeat, Visual};
pub use stage::{Painted, Stage};
pub use svg_image::SvgImage;
pub use text::font::{FamilyChain, FamilyId, FamilyList, FamilyTable, FontSpec, FontWeight};
pub use text::{Decoration, TextPainter, TextSize, TextStyle};
pub use ui::{
    Cursor, Drag, ElementState, Elements, Event, Interact, Interaction, Key, KeyCode, KeyPress,
    Modifiers, Response, ScrollExtent, Searchable, TextInput, TouchEvent, TouchPhase, Ui,
    WindowRegion,
};
pub use widgets::{
    BarChart, Branch, Button, CAPTION_BAR_HEIGHT, CAPTION_BUTTON_HEIGHT, CAPTION_BUTTON_WIDTH,
    Checkbox, ColumnWidth, CommandBar, CommandBarLabels, DataTable, Datum, Dialog, DownloadLabels,
    DownloadRow, DownloadState, Edit, FieldActions, FieldValue, Flow, FlowTarget, Heatmap,
    KeyRecorder, Link, Look, MAX_UNDO_STEPS, Menu, NavItem, PopupMenu, ProgressBar, RowMeta,
    ScrollArea, SearchField, Segmented, Select, SelectorBar, SettingRow, Slider, Stepper,
    StepperActions, Suggestion, Suggestions, Switch, TableColumn, TableEvent, TableLabels,
    TableState, TextEdit, TextField, TextFlow, UndoStack, WidgetColors, WidgetTheme,
    caption_buttons, field_points, fields, group, group_branches, info, info_with_link, paragraph,
    section_title, table_cell, table_row_key, toolbar, tooltip,
};

/// 使用方建树用的布局类型、自己画图标用的路径与混合模式，与这里是同一个 taffy、tiny-skia。
pub use taffy;
pub use tiny_skia;
pub use tiny_skia::Pixmap;
