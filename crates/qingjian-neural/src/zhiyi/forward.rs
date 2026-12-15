use super::input::Sequence;
use crate::NeuralError;

/// 模型的前向：一条输入序列 → 每个候选标记一个分。分词、对齐与序列拼法共用，只有这一步不同。
pub(super) trait Forward: Send + Sync {
    fn logits(&self, sequence: &Sequence) -> Result<Vec<f32>, NeuralError>;

    /// composition 头：每个音节槽位一行字表大小的 logits；没有这个头的实现返回 `None`。
    fn char_logits(&self, _sequence: &Sequence) -> Result<Option<Vec<Vec<f32>>>, NeuralError> {
        Ok(None)
    }

    /// 带音节白名单的 composition 头：只计算 `allowed[slot]` 指定列（其余列可填负无穷），避免无谓的全字表点积。
    fn char_logits_masked(
        &self,
        sequence: &Sequence,
        allowed: &[Option<&[u32]>],
    ) -> Result<Option<Vec<Vec<f32>>>, NeuralError> {
        let _ = allowed;
        self.char_logits(sequence)
    }

    /// 整句前向是否原生接受无候选的 `<bos> 前缀+上文 <eos> <mask>×音节 <eos>` 序列。
    fn uses_compose_prefix(&self) -> bool {
        false
    }
}
