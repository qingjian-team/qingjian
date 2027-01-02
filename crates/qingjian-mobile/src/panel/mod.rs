//! 移动端全自绘工具栏、高度调节手柄与覆盖面板（候选展开网格、布局切换、符号与 Emoji、编辑板、功能面板、定制工具栏、剪贴板/常用语/拆词、语音面板）。

mod accessibility;
mod catalog;
pub(crate) mod chrome;
mod clipboard;
mod edit;
mod functions;
mod grid;
mod hit;
mod pager;
mod picker;
mod pieces;
mod rect;
mod render;
mod resize;
mod state;
mod symbol_list;
mod toolbar;
mod voice;

pub use accessibility::panel_accessibility_nodes;
pub use catalog::draw::scroll_catalog_panel;
pub use catalog::layout::{
    catalog_grid_width, catalog_item_cell_at, catalog_step_category, catalog_tabs_max_scroll,
    catalog_tabs_scroll_axis,
};
pub use catalog::{catalog_category_names, catalog_items, record_catalog_use};
#[cfg(test)]
pub(crate) use clipboard::accessibility::clipboard_accessibility_nodes;
pub use clipboard::data::ClipboardData;
#[cfg(test)]
pub(crate) use clipboard::draw::clipboard_panel_max_scroll;
pub use clipboard::hit::clipboard_card_at;
pub use clipboard::layout::{
    phrase_group_bar_rect, phrase_group_max_scroll, visible_clipboard_images,
};
pub use clipboard::{
    add_clip_entry, add_clip_image_entry, clear_clip_entries, move_phrase_to_top,
    phrase_editor_json, remove_clip_entry, remove_phrase_entry, save_clip_as_phrase,
    save_phrase_entry, update_clip_entry,
};
pub use edit::edit_panel_tile_at;
pub use functions::feature::FunctionFeature;
#[cfg(test)]
pub(crate) use functions::{
    draw_functions_panel, functions_accessibility_nodes, hit_functions_panel,
};
pub use hit::PanelHit;
#[cfg(test)]
pub(crate) use pieces::piece_display_label;
pub use pieces::{nearest_piece_chip, piece_chip_at};
pub use render::{
    compute_panel_max_scroll, draw_active_panel, draw_expand_button, draw_idle_toolbar,
    hit_test_panel, panel_body_contains,
};
pub use resize::draw_resize_handle;
pub use state::{ActivePanel, CatalogKind, EditTile, QuickToggles};
pub use symbol_list::{
    MAX_COMMON_SYMBOL_ITEMS, MAX_NINE_KEY_PUNCT_ITEMS, parse_symbol_list, symbol_presets_json,
};
#[cfg(test)]
pub use toolbar::toolbar_buttons;
pub use toolbar::{
    ToolbarAction, ToolbarTool, expand_button_rect, resize_done_rect, toolbar_buttons_for,
    toolbar_card_rect, toolbar_middle_range,
};
pub use voice::{VoiceTarget, voice_target_at};
