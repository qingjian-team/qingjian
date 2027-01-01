//! 移动端全自绘输入法共享核心（iOS / Android 共用）。
//!
//! 职责边界见 `docs/design/mobile-ui.md`：
//! - 消费 `qingjian-core`（只读 mmap 词库与轻量语言模型）、`qingjian-render`（主题配色）与 `bamboo-slip`（画布/文字/脏矩形）；
//! - 承接全键盘/九宫格/数字布局、多点触控与手势状态机、分层底图缓存与脏矩形渲染；
//! - 对 Android 提供原生 Rust API，对 iOS 导出零 JSON 零拷贝 C ABI（见 `include/qingjian_mobile.h`）。

mod accessibility;
pub mod cloud;
mod error;
pub mod ffi;
mod gesture;
#[cfg(feature = "host-services")]
pub mod host;
mod keyboard;
mod layout;
mod overlays;
mod panel;
pub mod schemes;
mod session;
mod surface;
mod theme;
pub mod top_bar;

#[cfg(test)]
mod tests;

pub use accessibility::{AccessibilityNode, AccessibilityRole};
pub use bamboo_slip::{DirtyRect, TouchEvent, TouchPhase};
pub use error::MobileError;
pub use gesture::{GestureConfig, ShiftState, TouchOutcome};
pub use keyboard::MobileKeyboard;
pub use layout::{
    CandidateSlot, KeyAction, KeySlot, KeyStyle, KeyboardLayout, KeyboardMode, LayoutSpec,
    SPLIT_AUTO_MIN_WIDTH_PT, SPLIT_GAP_PERCENT_DEFAULT, SPLIT_GAP_PERCENT_MAX,
    SPLIT_GAP_PERCENT_MIN, STRIP_HEIGHT_PT, SideSlot, SplitConfig, SplitMode, SurfaceMetrics,
    ThumbSide, supports_split,
};
pub use panel::{
    ActivePanel, CatalogKind, MAX_COMMON_SYMBOL_ITEMS, MAX_NINE_KEY_PUNCT_ITEMS, QuickToggles,
    ToolbarAction, ToolbarTool, parse_symbol_list, symbol_presets_json,
};
pub use session::{
    CursorDirection, DisplayCandidate, EditAction, InputLanguage, InputSession, MobileOptions,
    ShellCommand, assemble_mobile_engine,
};
pub use surface::{KeyboardSurface, SurfaceFrame};
pub use theme::MobilePalette;
pub use top_bar::{
    CLIP_EDITOR_HEIGHT_PT, PHRASE_EDITOR_HEIGHT_PT, TRANSLATE_BAR_HEIGHT_PT, TopBar,
};
