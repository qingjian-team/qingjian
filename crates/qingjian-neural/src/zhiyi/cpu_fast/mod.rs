//! 知意 safetensors 模型的纯 Rust CPU SIMD 快路径：
//! - 使用按行对称 int8 矩阵乘（ARMv8.6 `i8mm` / ARM64 `dotprod` / x86_64 AVX-512 VNNI & AVX2）与专用推理线程池；
//! - `tok_embeddings`、`char_emb`、`ngram.codes` 均保留在 mmap 映射里按行零拷贝直读，大幅压低常驻内存与冷启动；
//! - 支持 `prefix_mask` 上下文前缀 KV 缓存（2 槽 LRU；未命中时单次全序列前向顺带填缓存，命中时只算后缀）；
//! - 支持 `compose` 字音白名单行剪枝（每音节只算读得出的几十行字向量点积）；
//! - 统一支持 1.4V2-Long-L12（含独立 `p2c_head`）、zhen-feather-1121/1127、ml-flash-1130、ml-pumpkin-1202。

mod config;
mod encoder;
mod head;
mod load;
mod ngram;
mod ops;
mod q8_row;

use std::sync::Mutex;

use candle_core::safetensors::MmapedSafetensors;

use super::forward::Forward;
use super::input::Sequence;
use crate::NeuralError;
use crate::hanzhang::{dot_f32, gelu_erf_inplace, run_in_pool};
use ngram::NGramCpu;
use ops::{MmapTable, QLinearCpu, build_rope_table, layer_norm_rows};
use q8_row::QuantScratch;

const INITIAL_ROPE_LEN: usize = 512;
const PREFIX_CACHE_SLOTS: usize = 2;

/// 逐层前缀 KV 缓存（每层 `(k, v)`）。
type KvLayers = Vec<(Vec<f32>, Vec<f32>)>;

struct EncoderLayerCpu {
    attn_norm: Option<Vec<f32>>,
    wqkv: QLinearCpu,
    wo: QLinearCpu,
    mlp_norm: Vec<f32>,
    wi: QLinearCpu,
    mlp_wo: QLinearCpu,
    sliding: bool,
}

struct HeadLayerCpu {
    norm1_w: Vec<f32>,
    norm1_b: Vec<f32>,
    in_proj: QLinearCpu,
    out_proj: QLinearCpu,
    norm2_w: Vec<f32>,
    norm2_b: Vec<f32>,
    linear1: QLinearCpu,
    linear2: QLinearCpu,
    ffn_dim: usize,
}

struct ComposeHeadCpu {
    /// 非共用头（1.4V2-Long-L12）的独立 `p2c_head` 层；共用头为空。
    p2c_layers: Vec<HeadLayerCpu>,
    out_norm_w: Vec<f32>,
    out_norm_b: Vec<f32>,
    out_linear: QLinearCpu,
    char_emb: MmapTable,
    char_bias: Vec<f32>,
}

/// 缓存一段上文前缀 `<bos> ... <eos>` 在编码器与选词头各层的 `(K, V)`（均为 `[heads, prefix_len, head_dim]`）。
struct CachedPrefix {
    ids: Vec<u32>,
    enc_kv: Vec<(Vec<f32>, Vec<f32>)>,
    head_kv: Vec<(Vec<f32>, Vec<f32>)>,
}

/// 跨次调用复用的工作缓冲与前缀缓存。
struct CpuState {
    rope_len: usize,
    rope_cos: Vec<f32>,
    rope_sin: Vec<f32>,

    x: Vec<f32>,
    norm: Vec<f32>,
    qkv: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    attn_out: Vec<f32>,
    proj_out: Vec<f32>,
    mlp_in: Vec<f32>,
    mlp_act: Vec<f32>,
    scores: Vec<f32>,
    q_scratch: QuantScratch,
    ng_in: Vec<f32>,
    ng_out: Vec<f32>,
    ng_active: Vec<usize>,
    row_scratch: Vec<f32>,

    /// 2 槽 LRU：常见场景下槽 0 存 `compose` 上文（带前缀），槽 1 存 `score` 上文。
    prefix_cache: Vec<CachedPrefix>,
}

impl CpuState {
    fn new(head_dim: usize, rope_theta: f64, width: usize) -> Self {
        let (rope_cos, rope_sin) = build_rope_table(INITIAL_ROPE_LEN, head_dim, rope_theta);
        Self {
            rope_len: INITIAL_ROPE_LEN,
            rope_cos,
            rope_sin,
            x: Vec::new(),
            norm: Vec::new(),
            qkv: Vec::new(),
            q: Vec::new(),
            k: Vec::new(),
            v: Vec::new(),
            attn_out: Vec::new(),
            proj_out: Vec::new(),
            mlp_in: Vec::new(),
            mlp_act: Vec::new(),
            scores: Vec::new(),
            q_scratch: QuantScratch::default(),
            ng_in: Vec::new(),
            ng_out: Vec::new(),
            ng_active: Vec::new(),
            row_scratch: vec![0f32; width],
            prefix_cache: Vec::with_capacity(PREFIX_CACHE_SLOTS),
        }
    }

    fn ensure_rope(&mut self, needed: usize, head_dim: usize, rope_theta: f64) {
        if needed <= self.rope_len {
            return;
        }
        let next = needed.next_power_of_two();
        let (cos, sin) = build_rope_table(next, head_dim, rope_theta);
        self.rope_cos = cos;
        self.rope_sin = sin;
        self.rope_len = next;
    }
}

pub(super) struct CpuForward {
    st: MmapedSafetensors,
    tok_emb: MmapTable,
    vocab_remap: Vec<u32>,
    unit_emb: MmapTable,
    tone_emb: Option<Vec<f32>>,
    cand_emb: Option<Vec<f32>>,
    ngram: Option<NGramCpu>,
    emb_norm: Vec<f32>,
    layers: Vec<EncoderLayerCpu>,
    final_norm: Vec<f32>,
    type_emb_choice: Vec<f32>,
    type_emb_p2c: Option<Vec<f32>>,
    choice_head: Vec<HeadLayerCpu>,
    scorer_norm_w: Vec<f32>,
    scorer_norm_b: Vec<f32>,
    scorer_hidden: QLinearCpu,
    scorer_out_w: Vec<f32>,
    scorer_out_b: f32,
    compose: Option<ComposeHeadCpu>,

    width: usize,
    intermediate: usize,
    heads: usize,
    head_dim: usize,
    window: usize,
    rope_theta: f64,
    eps: f32,
    head_eps: f32,
    prefix_mask: bool,
    shared_head: bool,
    sep_token: u32,

    state: Mutex<CpuState>,
}

/// 从 `[heads, len, head_dim]` 的完整 K/V 里提取前 `prefix_len` 位置的 `[heads, prefix_len, head_dim]` 切片。
fn extract_prefix_kv(
    k: &[f32],
    v: &[f32],
    heads: usize,
    total_len: usize,
    prefix_len: usize,
    head_dim: usize,
) -> (Vec<f32>, Vec<f32>) {
    let mut pk = Vec::with_capacity(heads * prefix_len * head_dim);
    let mut pv = Vec::with_capacity(heads * prefix_len * head_dim);
    let take = prefix_len * head_dim;
    for h in 0..heads {
        let base = h * total_len * head_dim;
        pk.extend_from_slice(&k[base..base + take]);
        pv.extend_from_slice(&v[base..base + take]);
    }
    (pk, pv)
}

impl Forward for CpuForward {
    fn logits(&self, sequence: &Sequence) -> Result<Vec<f32>, NeuralError> {
        run_in_pool(|| {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| NeuralError::Corrupt("zhiyi cpu state poisoned"))?;
            let state = &mut *guard;
            let (base_pos, _) = self.forward_choice_head(sequence, state)?;
            let m = sequence.markers.len();
            if m == 0 {
                return Ok(Vec::new());
            }
            let w = self.width;
            state.proj_out.resize(m * w, 0.0);
            for (idx, &pos) in sequence.markers.iter().enumerate() {
                let rel = (pos as usize)
                    .checked_sub(base_pos)
                    .ok_or(NeuralError::Corrupt("marker position outside hidden slice"))?;
                state.proj_out[idx * w..(idx + 1) * w]
                    .copy_from_slice(&state.x[rel * w..(rel + 1) * w]);
            }
            state.norm.resize(m * w, 0.0);
            layer_norm_rows(
                &state.proj_out,
                m,
                w,
                &self.scorer_norm_w,
                Some(&self.scorer_norm_b),
                self.head_eps,
                &mut state.norm,
            );
            state.attn_out.resize(m * w, 0.0);
            self.scorer_hidden.matmul_into(
                &state.norm[..m * w],
                m,
                &mut state.q_scratch,
                &mut state.attn_out[..m * w],
            );
            gelu_erf_inplace(&mut state.attn_out[..m * w]);
            let mut scores = Vec::with_capacity(m);
            for idx in 0..m {
                let row = &state.attn_out[idx * w..(idx + 1) * w];
                scores.push(dot_f32(row, &self.scorer_out_w) + self.scorer_out_b);
            }
            Ok(scores)
        })
    }

    fn char_logits(&self, sequence: &Sequence) -> Result<Option<Vec<Vec<f32>>>, NeuralError> {
        self.char_logits_masked(sequence, &[])
    }

    fn char_logits_masked(
        &self,
        sequence: &Sequence,
        allowed: &[Option<&[u32]>],
    ) -> Result<Option<Vec<Vec<f32>>>, NeuralError> {
        let Some(compose) = &self.compose else {
            return Ok(None);
        };
        let slots: Vec<u32> = (0..sequence.units.len() as u32)
            .filter(|&i| sequence.units[i as usize] != 0)
            .collect();
        if slots.is_empty() {
            return Ok(None);
        }
        run_in_pool(|| {
            let mut state = self
                .state
                .lock()
                .map_err(|_| NeuralError::Corrupt("zhiyi cpu state poisoned"))?;
            let filter = (!allowed.is_empty()).then_some(allowed);
            let rows = self.run_compose_readout(compose, sequence, &slots, filter, &mut state)?;
            Ok(Some(rows))
        })
    }

    fn uses_compose_prefix(&self) -> bool {
        true
    }
}
