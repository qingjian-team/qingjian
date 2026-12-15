//! 字级 decoder-only Transformer（[`CharLm`]）的前向与前文缓存。

mod cpu_fast;
mod prefix_cache;
mod projection;
mod q8_matrix;
mod threads;

pub(crate) use cpu_fast::{BeamTopK, FastBeamSession};
#[cfg(feature = "zhiyi")]
pub(crate) use cpu_fast::{axpy_f32, dot_f32, gelu_erf_inplace};
pub use prefix_cache::PrefixCache;
#[cfg(feature = "zhiyi")]
pub(crate) use threads::install as run_in_pool;

use std::sync::Arc;

use candle_core::{D, DType, Device, Module, Result, Tensor};
use candle_nn::{Embedding, LayerNorm, VarBuilder, layer_norm, ops};

use super::ModelConfig;
use projection::Projection;

pub(crate) use q8_matrix::Q8Matrix;

/// 掩码里未来位置加的值：够大到 softmax 后为 0，又在 f16 范围内。
const MASKED: f32 = -1.0e4;

/// 一层：pre-LN 自注意力 + pre-LN MLP，都带残差。
struct Block {
    ln1: LayerNorm,

    qkv: Projection,

    attn_proj: Projection,

    ln2: LayerNorm,

    fc: Projection,

    mlp_proj: Projection,
}

/// 词嵌入表：不量化时是 f16/f32 的整张表；量化时与输出层共享同一份 Q8 矩阵，
/// 查表只把要用的那几行还原成浮点，不再留一份 f16 原表。
enum TokenEmbedding {
    Dense(Embedding),

    Quantized(Arc<Q8Matrix>),
}

impl TokenEmbedding {
    fn forward(&self, idx: &Tensor, dtype: DType) -> Result<Tensor> {
        match self {
            Self::Dense(embedding) => embedding.forward(idx),
            Self::Quantized(matrix) => {
                let (b, t) = idx.dims2()?;
                let ids = idx.flatten_all()?.to_vec1::<u32>()?;
                let cols = matrix.cols();
                let mut values = vec![0f32; ids.len() * cols];
                for (i, &id) in ids.iter().enumerate() {
                    if (id as usize) < matrix.rows() {
                        matrix.row_into(id as usize, &mut values[i * cols..(i + 1) * cols]);
                    }
                }
                Tensor::from_vec(values, (b, t, cols), idx.device())?.to_dtype(dtype)
            }
        }
    }
}

/// 字级 decoder-only Transformer。张量名见 `tools/lm-train/model.py`。
pub struct CharLm {
    /// 词嵌入表；量化时整表是 int8（与输出层共享同一份 [`Q8Matrix`]），查表按行还原。
    tok_emb: TokenEmbedding,

    pos_emb: Tensor,

    blocks: Vec<Block>,

    ln_f: LayerNorm,

    /// 输出层复用输入嵌入。
    head: Projection,

    cfg: ModelConfig,

    device: Device,

    /// 中间量的精度（f32，或 Metal 上的 f16），也是不量化时权重的精度。
    dtype: DType,

    /// CPU Q8 模式下的纯切片快路径权重视图（与上面 `Projection::Quantized` 共享 Q8 矩阵，零权重复制）。
    fast: Option<cpu_fast::CpuFastWeights>,
}

/// 前向结束时是否计算输出层 logits。
#[derive(Clone, Copy)]
enum LogitsMode {
    /// 只构建 KV 缓存，跳过最终 LayerNorm 与词表投影。
    None,
    /// 只对最后一个位置算 logits（单步解码或 prefill 衔接首字生成）。
    LastOnly,
    /// 对输入每个位置都算 logits。
    All,
}

impl CharLm {
    /// `quantize` 为真时线性层与输出层量化成 Q8_0、词嵌入留 f16，其余按 `vb` 的精度（应为 f32）：
    /// CPU 上权重占的内存约为 f32 的四分之一。
    pub fn load(vb: VarBuilder, cfg: ModelConfig, device: Device, quantize: bool) -> Result<Self> {
        let dtype = vb.dtype();
        let embedding = if quantize {
            vb.to_dtype(DType::F16)
        } else {
            vb.clone()
        };
        let tok_weight = embedding.get((cfg.vocab_size, cfg.n_embd), "tok_emb.weight")?;
        let (tok_emb, head) = if quantize {
            let (rows, cols) = tok_weight.dims2()?;
            let values = tok_weight
                .to_dtype(DType::F32)?
                .flatten_all()?
                .to_vec1::<f32>()?;
            match Q8Matrix::quantize(&values, rows, cols) {
                Some(matrix) => {
                    let matrix = Arc::new(matrix);
                    // 整张表只留 int8，与输出层共用；原来那份 f16 不再需要。
                    drop(values);
                    drop(tok_weight);
                    (
                        TokenEmbedding::Quantized(matrix.clone()),
                        Projection::from_matrix(matrix),
                    )
                }
                None => (
                    TokenEmbedding::Dense(Embedding::new(tok_weight.clone(), cfg.n_embd)),
                    Projection::tied(tok_weight, false)?,
                ),
            }
        } else {
            (
                TokenEmbedding::Dense(Embedding::new(tok_weight.clone(), cfg.n_embd)),
                Projection::tied(tok_weight, false)?,
            )
        };
        let pos_emb = vb.get((cfg.context, cfg.n_embd), "pos_emb.weight")?;
        let c = cfg.n_embd;
        let mut blocks = Vec::with_capacity(cfg.n_layer);
        for i in 0..cfg.n_layer {
            let b = vb.pp(format!("blocks.{i}"));
            blocks.push(Block {
                ln1: layer_norm(c, 1e-5, b.pp("ln1"))?,
                qkv: Projection::load(b.pp("attn.qkv"), c, 3 * c, quantize)?,
                attn_proj: Projection::load(b.pp("attn.proj"), c, c, quantize)?,
                ln2: layer_norm(c, 1e-5, b.pp("ln2"))?,
                fc: Projection::load(b.pp("mlp.fc"), c, 4 * c, quantize)?,
                mlp_proj: Projection::load(b.pp("mlp.proj"), 4 * c, c, quantize)?,
            });
        }
        let ln_f = layer_norm(c, 1e-5, vb.pp("ln_f"))?;
        let fast = if quantize && device.is_cpu() {
            build_fast_weights(&tok_emb, &pos_emb, &blocks, &ln_f, &head, &cfg)?
        } else {
            None
        };
        Ok(Self {
            tok_emb,
            pos_emb,
            blocks,
            ln_f,
            head,
            cfg,
            device,
            dtype,
            fast,
        })
    }

    /// 在推理线程池内一次性跑完快路径束搜索回调；非 CPU Q8 模型返回 `None`。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn run_fast_beam<R: Send>(
        &self,
        prefix: &[u32],
        max_beam: usize,
        max_steps: usize,
        first_allowed: Option<&[u32]>,
        forbidden: &[u32],
        block_eos_step0: bool,
        f: impl FnOnce(&mut FastBeamSession<'_>, BeamTopK) -> R + Send,
    ) -> Option<R> {
        let weights = self.fast.as_ref()?;
        Some(threads::install(|| {
            let (mut session, first_top) = FastBeamSession::prefill(
                weights,
                prefix,
                max_beam,
                max_steps,
                max_beam,
                first_allowed,
                forbidden,
                block_eos_step0,
            );
            f(&mut session, first_top)
        }))
    }

    /// 在推理线程池内复用快路径前缀缓存，计算每条候选序列的精确 P2C log 概率（与束搜索同口径）。
    pub(crate) fn score_fast_p2c(
        &self,
        prefix: &[u32],
        tails: &[&[u32]],
        include_eos: bool,
        per_tail_allowed: Option<&[cpu_fast::TailAllowed]>,
    ) -> Option<Vec<f64>> {
        let weights = self.fast.as_ref()?;
        Some(threads::install(|| {
            FastBeamSession::score_after_prefix(
                weights,
                prefix,
                tails,
                include_eos,
                per_tail_allowed,
            )
        }))
    }

    pub fn config(&self) -> &ModelConfig {
        &self.cfg
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    /// 因果掩码 `[t, past + t]`：前 `past` 列是前文，全部可见；后面 `t` 列里未来位置加上极小值。
    fn causal_mask(&self, t: usize, past: usize) -> Result<Tensor> {
        let width = past + t;
        let data: Vec<f32> = (0..t)
            .flat_map(|i| (0..width).map(move |j| if j > past + i { MASKED } else { 0.0 }))
            .collect();
        Tensor::from_vec(data, (t, width), &self.device)?.to_dtype(self.dtype)
    }

    /// 一层注意力。`past` 是前文的 K / V（`[1, h, p, d]` 或 `[b, h, p, d]`），有就拼在本段 K / V 前面。
    /// 返回输出与拼好的 K / V（`[b, h, p + t, d]`），记缓存用。
    fn attention(
        &self,
        block: &Block,
        x: &Tensor,
        mask: Option<&Tensor>,
        past: Option<(&Tensor, &Tensor)>,
    ) -> Result<(Tensor, Tensor, Tensor)> {
        let (b, t, c) = x.dims3()?;
        let h = self.cfg.n_head;
        let d = c / h;
        let qkv = block.qkv.forward(x)?;
        let q = qkv
            .narrow(2, 0, c)?
            .reshape((b, t, h, d))?
            .transpose(1, 2)?
            .contiguous()?;
        let k = qkv
            .narrow(2, c, c)?
            .reshape((b, t, h, d))?
            .transpose(1, 2)?
            .contiguous()?;
        let v = qkv
            .narrow(2, 2 * c, c)?
            .reshape((b, t, h, d))?
            .transpose(1, 2)?
            .contiguous()?;
        let (k_all, v_all) = match past {
            Some((pk, pv)) => {
                if pk.dim(0)? == b {
                    (Tensor::cat(&[pk, &k], 2)?, Tensor::cat(&[pv, &v], 2)?)
                } else {
                    let p = pk.dim(2)?;
                    let pk = pk.broadcast_as((b, h, p, d))?.contiguous()?;
                    let pv = pv.broadcast_as((b, h, p, d))?.contiguous()?;
                    (Tensor::cat(&[&pk, &k], 2)?, Tensor::cat(&[&pv, &v], 2)?)
                }
            }
            None => (k, v),
        };
        let scale = 1.0 / (d as f64).sqrt();
        let att = (q.matmul(&k_all.transpose(2, 3)?.contiguous()?)? * scale)?;
        let att = match mask {
            Some(mask) => att.broadcast_add(mask)?,
            None => att,
        };
        let att = ops::softmax_last_dim(&att)?;
        let y = att.matmul(&v_all)?;
        let y = y.transpose(1, 2)?.contiguous()?.reshape((b, t, c))?;
        Ok((block.attn_proj.forward(&y)?, k_all, v_all))
    }

    /// 跑一段 token：`idx` 形状 `[b, t]`，位置从 `past` 的长度接着数；`record` 为真时把每层的 K / V
    /// 连同前文一起收成缓存返回。按 `logits_mode` 决定是否投影输出层。
    fn run(
        &self,
        idx: &Tensor,
        past: Option<&PrefixCache>,
        record: bool,
        logits_mode: LogitsMode,
    ) -> Result<(Option<Tensor>, Option<PrefixCache>)> {
        let (_, t) = idx.dims2()?;
        let offset = past.map_or(0, PrefixCache::len);
        // t == 1 时所有过去位置和当前位置都可见，掩码全 0，无需分配与相加
        let mask = if t > 1 {
            Some(self.causal_mask(t, offset)?)
        } else {
            None
        };
        let pos = self.pos_emb.narrow(0, offset, t)?;
        let mut x = self.tok_emb.forward(idx, self.dtype)?.broadcast_add(&pos)?;
        let mut keys = Vec::new();
        let mut values = Vec::new();
        for (i, block) in self.blocks.iter().enumerate() {
            let layer_past = past
                .filter(|cache| !cache.is_empty())
                .map(|cache| (&cache.keys[i], &cache.values[i]));
            let (a, k, v) =
                self.attention(block, &block.ln1.forward(&x)?, mask.as_ref(), layer_past)?;
            if record {
                keys.push(k);
                values.push(v);
            }
            x = (x + a)?;
            let m = block
                .mlp_proj
                .forward(&block.fc.forward(&block.ln2.forward(&x)?)?.gelu_erf()?)?;
            x = (x + m)?;
        }
        let logits = match logits_mode {
            LogitsMode::None => None,
            LogitsMode::LastOnly => {
                let last = if t > 1 { x.narrow(1, t - 1, 1)? } else { x };
                let last = self.ln_f.forward(&last)?;
                Some(self.head.forward(&last)?)
            }
            LogitsMode::All => {
                let x = self.ln_f.forward(&x)?;
                Some(self.head.forward(&x)?)
            }
        };
        let cache = record.then_some(PrefixCache {
            keys,
            values,
            len: offset + t,
        });
        Ok((logits, cache))
    }

    /// 前向：`idx` 形状 `[b, t]`（u32），返回 logits `[b, t, vocab]`。
    pub fn forward(&self, idx: &Tensor) -> Result<Tensor> {
        threads::install(|| Ok(self.run(idx, None, false, LogitsMode::All)?.0.unwrap()))
    }

    /// 每个位置对下一个 token 的 log-softmax，`[b, t, vocab]`，f32。
    pub fn log_probs(&self, idx: &Tensor) -> Result<Tensor> {
        threads::install(|| {
            let logits = self
                .run(idx, None, false, LogitsMode::All)?
                .0
                .unwrap()
                .to_dtype(DType::F32)?;
            ops::log_softmax(&logits, D::Minus1)
        })
    }

    /// 算一段前文的 K / V 缓存（跳过输出层词表投影）；空前文给空缓存。
    pub fn prefix_cache(&self, ids: &[u32]) -> Result<PrefixCache> {
        if ids.is_empty() {
            return Ok(PrefixCache {
                keys: Vec::new(),
                values: Vec::new(),
                len: 0,
            });
        }
        let idx = Tensor::from_vec(ids.to_vec(), (1, ids.len()), &self.device)?;
        let (_, cache) = threads::install(|| self.run(&idx, None, true, LogitsMode::None))?;
        Ok(cache.expect("record was requested"))
    }

    /// 一次前向跑完整段前缀，仅对最后一位计算下一步 log-softmax（`[1, vocab]`，f32），并返回整段 KV 缓存。
    pub fn prefill_step(&self, ids: &[u32]) -> Result<(Tensor, PrefixCache)> {
        let idx = Tensor::from_vec(ids.to_vec(), (1, ids.len()), &self.device)?;
        threads::install(|| {
            let (logits, cache) = self.run(&idx, None, true, LogitsMode::LastOnly)?;
            let last = logits.unwrap().squeeze(1)?.to_dtype(DType::F32)?;
            Ok((
                ops::log_softmax(&last, D::Minus1)?,
                cache.expect("record was requested"),
            ))
        })
    }

    /// 接着缓存推进一段（`idx` 形状 `[b, t]`），返回最后一位对下一个 token 的 log-softmax（`[b, vocab]`，f32）
    /// 与长出这一段之后的新缓存。逐字生成用。
    pub fn step(&self, cache: &PrefixCache, idx: &Tensor) -> Result<(Tensor, PrefixCache)> {
        threads::install(|| {
            let (logits, next) = self.run(idx, Some(cache), true, LogitsMode::LastOnly)?;
            let last = logits.unwrap().squeeze(1)?.to_dtype(DType::F32)?;
            Ok((
                ops::log_softmax(&last, D::Minus1)?,
                next.expect("record was requested"),
            ))
        })
    }

    /// 接在前文缓存后面的一段（`[b, t]`）每个位置对下一个 token 的 log-softmax，`[b, t, vocab]`，f32。
    /// 前文长度加 `t` 不能超过模型上下文。
    pub fn log_probs_after(&self, cache: &PrefixCache, idx: &Tensor) -> Result<Tensor> {
        threads::install(|| {
            let logits = self
                .run(idx, Some(cache), false, LogitsMode::All)?
                .0
                .unwrap()
                .to_dtype(DType::F32)?;
            ops::log_softmax(&logits, D::Minus1)
        })
    }
}

fn extract_layer_norm(ln: &LayerNorm) -> Result<cpu_fast::CpuLayerNorm> {
    let gamma = ln.weight().to_dtype(DType::F32)?.to_vec1::<f32>()?;
    let beta = match ln.bias() {
        Some(b) => b.to_dtype(DType::F32)?.to_vec1::<f32>()?,
        None => vec![0.0; gamma.len()],
    };
    Ok(cpu_fast::CpuLayerNorm { gamma, beta })
}

fn build_fast_weights(
    tok_emb: &TokenEmbedding,
    pos_emb: &Tensor,
    blocks: &[Block],
    ln_f: &LayerNorm,
    head: &Projection,
    cfg: &ModelConfig,
) -> Result<Option<cpu_fast::CpuFastWeights>> {
    let TokenEmbedding::Quantized(tok_matrix) = tok_emb else {
        return Ok(None);
    };
    let Some(head_lin) = head.to_cpu_linear() else {
        return Ok(None);
    };
    let mut cpu_blocks = Vec::with_capacity(blocks.len());
    for block in blocks {
        let (Some(qkv), Some(attn_proj), Some(fc), Some(mlp_proj)) = (
            block.qkv.to_cpu_linear(),
            block.attn_proj.to_cpu_linear(),
            block.fc.to_cpu_linear(),
            block.mlp_proj.to_cpu_linear(),
        ) else {
            return Ok(None);
        };
        cpu_blocks.push(cpu_fast::CpuBlock {
            ln1: extract_layer_norm(&block.ln1)?,
            qkv,
            attn_proj,
            ln2: extract_layer_norm(&block.ln2)?,
            fc,
            mlp_proj,
        });
    }
    let pos_vec = pos_emb
        .to_dtype(DType::F32)?
        .flatten_all()?
        .to_vec1::<f32>()?;
    Ok(Some(cpu_fast::CpuFastWeights {
        tok_emb: tok_matrix.clone(),
        pos_emb: pos_vec,
        blocks: cpu_blocks,
        ln_f: extract_layer_norm(ln_f)?,
        head: head_lin.matrix,
        cfg: cfg.clone(),
        buffers: std::sync::Mutex::new(None),
    }))
}
