//! 选词模型的接口。

use super::{CharTable, ChoiceProfile};

/// 选词模型：给盖住整段输入的几条候选各打一个分，壳在停顿后经后台线程调用（见 `engine::choice` 的模块说明）。
///
/// 对齐在按键回调里同步做（便宜，只查表），打分在后台线程做（一页几十毫秒）。
pub trait ChoiceModel: Send + Sync {
    /// 中文候选：按它的音节把敲的键对成模型的输入单元；盖不住整段输入（只对上一部分、对不上）返回 `None`，不参与比较。
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>>;

    /// 英文补全：敲的字母的输入单元。
    fn letter_units(&self, keys: &str) -> Vec<u32>;

    /// 每条候选的分（越大越合适），与 `texts` 一一对应；算不了返回空 Vec。
    fn score(&self, context: &str, typed: &[u32], texts: &[&str]) -> Vec<f32>;

    /// 按音节出字：`syllables` 是敲的每个音节与它敲全了没有，返回每个音节一行的字分布（整句词图用）。
    /// 模型没有这个头、或有音节对不上模型的输入单元时返回 `None`。
    fn compose(&self, _context: &str, _syllables: &[(&str, bool)]) -> Option<CharTable> {
        None
    }

    /// 模型带不带整句解码器。带的不出字分布，整句用 [`Self::compose_sentences`] 要。
    fn has_sentence_composer(&self) -> bool {
        false
    }

    /// 按音节生成最多 `k` 条整句，最好的在前；不带整句解码器时返回空。
    fn compose_sentences(
        &self,
        _context: &str,
        _syllables: &[(&str, bool)],
        _k: usize,
    ) -> Vec<String> {
        Vec::new()
    }

    /// 该模型的打分融合与上下文参数档案；未覆盖时用缺省值。
    fn profile(&self) -> ChoiceProfile {
        ChoiceProfile::default()
    }
}
