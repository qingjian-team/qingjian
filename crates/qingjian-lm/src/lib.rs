//! 整句转换用的词级语言模型：实现 Core 的 `LanguageModel` trait。
//!
//! 随包默认使用青简自训的词级三元语言模型 [`TrigramModel`]（「含章·章句」，`.qjm` 容器 `Kind::TrigramModel`，
//! 亦向下兼容裸 `ZYNGRAM1` `.ngram` 文件）：同时实现 `LanguageModel`（整句词图与上屏后继联想）与
//! `PhraseModel`（选词重排比整段候选），通过 `Arc<TrigramModel>` 共用一次零拷贝映射。
//!
//! 另保留旧版二元模型 [`BigramModel`]（`lm.qj` 或 `lm-unigram.tsv` / `lm-bigram.tsv`，由 `tools/dict-convert bigram` 统计）
//! 以及插值组合器 [`MixedModel`]（权重 [`TRIGRAM_WEIGHT`]），供向下兼容与离线评测对比。

mod bigram_model;
mod bundled;
mod error;
mod mixed_model;
mod successor;
mod trigram;
mod word_entry;

pub use bigram_model::{BigramModel, SENTENCE_START};
pub use bundled::{
    BIGRAM_FILE, LanguageModelFiles, LoadedLanguageModel, ZHANGJU_FULL_FILE, ZHANGJU_LITE_FILE,
};
pub use error::LmError;
pub use mixed_model::{MixedModel, TRIGRAM_WEIGHT};
pub use trigram::TrigramModel;
