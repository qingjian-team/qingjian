//! 整句转换用的词级语言模型：实现 Core 的 `LanguageModel` trait。
//!
//! 随包使用青简自训的词级三元语言模型 [`TrigramModel`]（「含章·章句」，`.qjm` 容器 `Kind::TrigramModel`，
//! 亦兼容裸 `ZYNGRAM1` `.ngram` 文件）：同时实现 `LanguageModel`（整句词图与上屏后继联想）与
//! `PhraseModel`（选词重排比整段候选），通过 `Arc<TrigramModel>` 共用一次零拷贝映射。

mod bundled;
mod error;
mod trigram;

pub use bundled::{LanguageModelFiles, ZHANGJU_FULL_FILE, ZHANGJU_LITE_FILE};
pub use error::LmError;
pub use trigram::TrigramModel;
