//! 释义兜底：[`qingjian_core::GlossFiller`] 的网络实现。
//!
//! 独立线程、独立通道，与联想互不干扰：把主线程送来的词攒成一小批（等 [`worker::BATCH_WAIT`] 或攒够
//! [`worker::BATCH_SIZE`]），一次请求让模型给每个词写 1–2 条学习语言的译词（提示词与 `gloss-gen` 同源，
//! 只要当前学习语言），解析、清洗后逐条回给主线程。问过的词本进程内不再问，失败也不重试（下次上屏再说）。
//! 另有一条线程做整段翻译（[`phrase`]）：上屏的整句等没有现成译词的中文翻成学习语言，给生词本的时间线。

#[cfg(feature = "network")]
mod cloud_gloss_filler;
#[cfg(feature = "network")]
mod phrase;
pub(crate) mod prompt;
#[cfg(feature = "network")]
mod worker;

#[cfg(feature = "network")]
pub use cloud_gloss_filler::CloudGlossFiller;
