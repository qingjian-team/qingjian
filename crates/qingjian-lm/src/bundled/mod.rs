//! 随包语言模型文件的查找与加载：桌面端优先完整版「含章·章句」，移动端优先轻量版。

mod files;

pub use files::LanguageModelFiles;

/// 桌面端（macOS / Windows / Linux）随包的「含章·章句」完整版三元模型文件名。
pub const ZHANGJU_FULL_FILE: &str = "zhangju-full.qjm";

/// 移动端（Android）随包的「含章·章句」轻量版三元模型文件名。
pub const ZHANGJU_LITE_FILE: &str = "zhangju-lite.qjm";
