//! CPU Q8 零分配快路径：针对 `CharLm` 的 P2C 束搜索做
//! 1. **跨按键 LCP 前缀 KV 缓存复用**：固定 `[n_head, max_prefix, head_dim]` 布局，连续按键只增量计算新增后缀；
//! 2. **拆分式只读前缀 + 逐束增量 KV**：束重排仅拷贝已生成步，不动前缀；
//! 3. **直接原始 logits 挑 Top-K + 阈值裁剪 `logsumexp`**：跳过 99% 无效 `exp()` 与整行写回/拷贝；
//! 4. **全切片无 Tensor 分配 + NEON 向量注意力与多头并行 Prefill**。

use std::sync::{Arc, Mutex};

use super::q8_matrix::Q8Matrix;
use crate::hanzhang::config::ModelConfig;

/// 单层归一化参数（长度均为 `n_embd`）。
mod attention;
mod kv_cache;
mod ops;
mod session;
mod top_k;
mod workspace;

#[cfg(test)]
mod tests;

#[cfg(feature = "zhiyi")]
pub(crate) use ops::{axpy_f32, dot_f32, gelu_erf_inplace};
pub(crate) use session::FastBeamSession;

use kv_cache::SplitKvCache;
use workspace::Workspace;

pub(super) struct CpuLayerNorm {
    pub gamma: Vec<f32>,
    pub beta: Vec<f32>,
}

/// 单层 Q8 线性投影（与 [`super::Projection::Quantized`] 共享同一份 `Arc<Q8Matrix>`，零权重复制）。
pub(super) struct CpuLinear {
    pub matrix: Arc<Q8Matrix>,
    pub bias: Option<Vec<f32>>,
}

impl CpuLinear {
    #[inline]
    fn forward_into(
        &self,
        x: &[f32],
        m: usize,
        xq: &mut Vec<i8>,
        xs: &mut Vec<f32>,
        out: &mut [f32],
    ) {
        self.matrix
            .matmul_into(x, m, self.bias.as_deref(), xq, xs, out);
    }
}

/// 单层 Transformer 权重。
pub(super) struct CpuBlock {
    pub ln1: CpuLayerNorm,
    pub qkv: CpuLinear,
    pub attn_proj: CpuLinear,
    pub ln2: CpuLayerNorm,
    pub fc: CpuLinear,
    pub mlp_proj: CpuLinear,
}

/// 跨查询复用的缓存包（避免每次查询反复分配/清零数 MB，并支持跨按键 LCP 前缀 KV 复用）。
pub(super) struct FastBuffers {
    kv: SplitKvCache,
    ws: Workspace,
    /// 当前留在 `kv.prefix_k / prefix_v` 中的前缀 token 序列。
    cached_prefix: Vec<u32>,
}

/// 纯切片 CPU Q8 权重视图（与 `CharLm` 共享 Q8 矩阵）。
pub(super) struct CpuFastWeights {
    pub tok_emb: Arc<Q8Matrix>,
    pub pos_emb: Vec<f32>,
    pub blocks: Vec<CpuBlock>,
    pub ln_f: CpuLayerNorm,
    pub head: Arc<Q8Matrix>,
    pub cfg: ModelConfig,
    pub buffers: Mutex<Option<FastBuffers>>,
}

/// 单条候选逐位置的合法 token ID 集合（用于教师强制打分时的受约束 `head` 行剪枝）。
pub(crate) type TailAllowed = Option<Vec<Vec<u32>>>;

/// 单条束的一步候选摘要：前 `k` 个 `(token, log_prob)` 与 `<eos>` 的 `log_prob`。
pub(crate) struct BeamTopK {
    pub top: Vec<(u32, f32)>,
    pub eos_lp: f32,
}
