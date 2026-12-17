//! 功能面板一格的图标画法。

use crate::surface::icons::PanelIcon;

pub(in crate::panel) enum FeatureVisual {
    Icon(PanelIcon),
    Glyph(&'static str),
}
