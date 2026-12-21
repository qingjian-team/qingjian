//! 符号与表情面板的整体几何。

use crate::layout::{KeyboardLayout, ThumbSide};
use crate::panel::CatalogKind;
use crate::panel::catalog::layout::CATALOG_BOTTOM_KEY_PT;
use crate::panel::catalog::layout::CATALOG_BOTTOM_PT;
use crate::panel::catalog::layout::CATALOG_SIDE_FRACTION;
use crate::panel::rect::PanelRect;

pub(in crate::panel) struct CatalogGeometry {
    pub(in crate::panel) symbols: bool,
    pub(in crate::panel) side_column: bool,
    pub(in crate::panel) grid: PanelRect,
    pub(in crate::panel) side: PanelRect,
    pub(in crate::panel) bottom_tabs: PanelRect,
    pub(in crate::panel) bottom_key: PanelRect,
    pub(in crate::panel) column_back: Option<PanelRect>,
}

pub(in crate::panel) fn catalog_geometry(
    layout: &KeyboardLayout,
    kind: CatalogKind,
) -> CatalogGeometry {
    let scale = layout.scale;
    let w = layout.width_px as f32;
    let h = layout.height_px as f32;
    let header_h = layout.strip_height_px;
    let bottom_h = CATALOG_BOTTOM_PT * scale;
    let bottom_key_w = CATALOG_BOTTOM_KEY_PT * scale;
    let symbols = kind == CatalogKind::Symbols;
    let side_column = symbols && layout.thumb_side != ThumbSide::None;
    let side_w = w / CATALOG_SIDE_FRACTION;

    if side_column {
        let right_thumb = layout.thumb_side == ThumbSide::Right;
        let tabs_x = if right_thumb {
            (w - side_w).max(0.0)
        } else {
            0.0
        };
        let action_x = if right_thumb {
            0.0
        } else {
            (w - side_w).max(0.0)
        };
        CatalogGeometry {
            symbols,
            side_column,
            grid: PanelRect {
                x: side_w,
                y: 0.0,
                w: (w - side_w * 2.0).max(1.0),
                h,
            },
            side: PanelRect {
                x: action_x,
                y: 0.0,
                w: side_w,
                h,
            },
            bottom_tabs: PanelRect {
                x: tabs_x,
                y: 0.0,
                w: side_w,
                h: (h - bottom_h).max(1.0),
            },
            bottom_key: PanelRect {
                x: 0.0,
                y: h,
                w: 0.0,
                h: 0.0,
            },
            column_back: Some(PanelRect {
                x: tabs_x,
                y: (h - bottom_h).max(0.0),
                w: side_w,
                h: bottom_h,
            }),
        }
    } else if symbols {
        CatalogGeometry {
            symbols,
            side_column,
            grid: PanelRect {
                x: 0.0,
                y: 0.0,
                w: (w - side_w).max(1.0),
                h: (h - bottom_h).max(1.0),
            },
            side: PanelRect {
                x: (w - side_w).max(0.0),
                y: 0.0,
                w: side_w,
                h: (h - bottom_h).max(1.0),
            },
            bottom_tabs: PanelRect {
                x: 0.0,
                y: (h - bottom_h).max(0.0),
                w: (w - bottom_key_w).max(1.0),
                h: bottom_h,
            },
            bottom_key: PanelRect {
                x: (w - bottom_key_w).max(0.0),
                y: (h - bottom_h).max(0.0),
                w: bottom_key_w,
                h: bottom_h,
            },
            column_back: None,
        }
    } else {
        CatalogGeometry {
            symbols,
            side_column,
            grid: PanelRect {
                x: 0.0,
                y: header_h,
                w,
                h: (h - header_h - bottom_h).max(1.0),
            },
            side: PanelRect {
                x: w,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
            bottom_tabs: PanelRect {
                x: 0.0,
                y: (h - bottom_h).max(0.0),
                w: (w - bottom_key_w).max(1.0),
                h: bottom_h,
            },
            bottom_key: PanelRect {
                x: (w - bottom_key_w).max(0.0),
                y: (h - bottom_h).max(0.0),
                w: bottom_key_w,
                h: bottom_h,
            },
            column_back: None,
        }
    }
}
