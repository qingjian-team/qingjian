//! 右键菜单：几个菜单项的序号与 [`OpenedMenu`]。

/// 剪贴板历史卡片与常用语卡片共用的前几项，序号与 `view::clip_menu_items` / `view::phrase_menu_items` 对应。
pub const MENU_PASTE: usize = 0;

pub const MENU_COPY: usize = 1;

pub const MENU_EDIT: usize = 2;

/// 剪贴板历史卡片菜单的「存为常用语」与「删除」。
pub const CLIP_MENU_SAVE_PHRASE: usize = 3;

pub const CLIP_MENU_DELETE: usize = 4;

/// 常用语卡片菜单的「删除」。
pub const PHRASE_MENU_DELETE: usize = 3;

/// 开着的右键菜单。
pub struct OpenedMenu {
    pub index: usize,

    pub position: (f32, f32),
}
