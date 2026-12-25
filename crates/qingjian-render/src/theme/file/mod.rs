//! 主题文件 `theme.json` 的结构，见 `docs/design/theme.md`。只管反序列化，解析引用、实例化在别处。

mod adaptive;
mod color;
mod decorations;
mod font;
mod keyboard;
mod material;
mod menu;
mod meta;
pub(crate) mod node;
mod panel;
mod status;
mod status_labels;
mod text;
mod windows;

use std::collections::HashMap;

use serde::Deserialize;

pub(crate) use adaptive::Adaptive;
pub(crate) use color::{ColorRef, ColorSpec, ColorValue};
pub(crate) use decorations::DecorationsSpec;
pub(crate) use font::{BundledFont, FontRef, FontStyle};
pub(crate) use keyboard::KeyboardSpec;
pub(crate) use material::{MaterialAppearance, MaterialSpec};
pub(crate) use menu::MenuSpec;
pub(crate) use meta::{LockedAppearance, Meta};
pub(crate) use panel::PanelSpec;
pub(crate) use status::StatusSpec;
pub(crate) use status_labels::StatusLabels;
pub(crate) use text::TextSettings;
pub(crate) use windows::Windows;

use node::NodeSpec;

/// 当前认得的最高格式版本。
pub(crate) const SCHEMA: u32 = 1;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct ThemeFile {
    /// 格式版本，只在不兼容改动时加一。
    pub(crate) schema: u32,

    pub(crate) meta: Meta,

    /// 命名颜色，节点里用 `@名字` 引用。
    #[serde(default)]
    pub(crate) variables: HashMap<String, Adaptive<ColorValue>>,

    pub(crate) text: TextSettings,

    /// 随主题带的字体文件。
    #[serde(default)]
    pub(crate) fonts: Vec<BundledFont>,

    /// 可复用的节点（组件），`use` / `repeat` 按名字引用。
    #[serde(default)]
    pub(crate) components: HashMap<String, NodeSpec>,

    pub(crate) windows: Windows,

    /// 窗口底下垫的系统材质；不写是不透明的窗口。
    pub(crate) material: Option<MaterialSpec>,

    pub(crate) status_bar: StatusSpec,

    pub(crate) keyboard: KeyboardSpec,

    pub(crate) panel: PanelSpec,

    /// 候选右键菜单的样式；不写就用控件自己的浅色 / 深色配色。
    #[serde(default)]
    pub(crate) menu: MenuSpec,
}
