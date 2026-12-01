//! 随包语言模型文件的查找与加载：桌面端优先完整版「含章·章句」，移动端优先轻量版，
//! 都没有时向下兼容旧二元 `lm.qj` 或 TSV。

mod files;
mod loaded;

pub use files::LanguageModelFiles;
pub use loaded::LoadedLanguageModel;

/// 桌面端（macOS / Windows / Linux）随包的「含章·章句」完整版三元模型文件名。
pub const ZHANGJU_FULL_FILE: &str = "zhangju-full.qjm";

/// 移动端（Android）随包的「含章·章句」轻量版三元模型文件名。
pub const ZHANGJU_LITE_FILE: &str = "zhangju-lite.qjm";

/// 旧版二元语言模型容器文件名（向下兼容，不再随包）。
pub const BIGRAM_FILE: &str = "lm.qj";
