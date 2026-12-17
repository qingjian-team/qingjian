//! 编辑板的几何。

use crate::panel::rect::PanelRect;

pub(in crate::panel) struct EditPanelGeometry {
    pub(in crate::panel) pad: PanelRect,
    pub(in crate::panel) select: PanelRect,
    pub(in crate::panel) delete: PanelRect,
    pub(in crate::panel) copy: PanelRect,
    pub(in crate::panel) cut: PanelRect,
    pub(in crate::panel) start: PanelRect,
    pub(in crate::panel) select_all: PanelRect,
    pub(in crate::panel) end: PanelRect,
    pub(in crate::panel) paste: PanelRect,
}
