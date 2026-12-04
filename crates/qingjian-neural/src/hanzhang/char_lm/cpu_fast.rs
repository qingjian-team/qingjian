//! CPU Q8 零分配快路径：针对 `CharLm` 的 P2C 束搜索做
//! 1. **跨按键 LCP 前缀 KV 缓存复用**：固定 `[n_head, max_prefix, head_dim]` 布局，连续按键只增量计算新增后缀；
//! 2. **拆分式只读前缀 + 逐束增量 KV**：束重排仅拷贝已生成步，不动前缀；
//! 3. **直接原始 logits 挑 Top-K + 阈值裁剪 `logsumexp`**：跳过 99% 无效 `exp()` 与整行写回/拷贝；
//! 4. **全切片无 Tensor 分配 + NEON 向量注意力与多头并行 Prefill**。

use std::sync::{Arc, Mutex};

use rayon::prelude::{IntoParallelIterator, ParallelIterator, ParallelSliceMut};

use super::q8_matrix::Q8Matrix;
use crate::hanzhang::config::ModelConfig;
use crate::hanzhang::vocab::EOS;

/// 单层归一化参数（长度均为 `n_embd`）。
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

/// 拆分式 KV 缓存：
/// - 前缀按固定步幅 `[n_head, max_prefix, head_dim]` 存放（长度变化不搬移旧位置，支持 LCP 增量复用）；
/// - 解码段按 `[max_beam, n_head, max_steps, head_dim]` 预分配连续布局。
struct SplitKvCache {
    n_layer: usize,
    n_head: usize,
    head_dim: usize,
    max_prefix: usize,
    prefix_len: usize,
    max_beam: usize,
    max_steps: usize,
    /// 每层 `[n_head * max_prefix * head_dim]`
    prefix_k: Vec<Vec<f32>>,
    prefix_v: Vec<Vec<f32>>,
    /// 每层 `[max_beam * n_head * max_steps * head_dim]`
    dec_k: Vec<Vec<f32>>,
    dec_v: Vec<Vec<f32>>,
    /// 重排束时复用的临时缓冲
    scratch_k: Vec<f32>,
    scratch_v: Vec<f32>,
}

impl SplitKvCache {
    #[allow(clippy::too_many_arguments)]
    fn ensure_capacity(
        &mut self,
        n_layer: usize,
        n_head: usize,
        head_dim: usize,
        max_prefix: usize,
        prefix_len: usize,
        max_beam: usize,
        max_steps: usize,
    ) -> bool {
        let layout_changed = self.n_layer != n_layer
            || self.n_head != n_head
            || self.head_dim != head_dim
            || self.max_prefix != max_prefix;
        self.n_layer = n_layer;
        self.n_head = n_head;
        self.head_dim = head_dim;
        self.max_prefix = max_prefix;
        self.prefix_len = prefix_len;
        self.max_beam = max_beam;
        self.max_steps = max_steps;

        let pre_size = n_head * max_prefix * head_dim;
        let dec_size = max_beam * n_head * max_steps * head_dim;
        if self.prefix_k.len() < n_layer {
            self.prefix_k.resize_with(n_layer, Vec::new);
            self.prefix_v.resize_with(n_layer, Vec::new);
            self.dec_k.resize_with(n_layer, Vec::new);
            self.dec_v.resize_with(n_layer, Vec::new);
        }
        for i in 0..n_layer {
            if self.prefix_k[i].len() < pre_size {
                self.prefix_k[i].resize(pre_size, 0.0);
                self.prefix_v[i].resize(pre_size, 0.0);
            }
            if self.dec_k[i].len() < dec_size {
                self.dec_k[i].resize(dec_size, 0.0);
                self.dec_v[i].resize(dec_size, 0.0);
            }
        }
        if self.scratch_k.len() < dec_size {
            self.scratch_k.resize(dec_size, 0.0);
            self.scratch_v.resize(dec_size, 0.0);
        }
        layout_changed
    }

    fn new(
        n_layer: usize,
        n_head: usize,
        head_dim: usize,
        max_prefix: usize,
        prefix_len: usize,
        max_beam: usize,
        max_steps: usize,
    ) -> Self {
        let mut s = Self {
            n_layer: 0,
            n_head: 0,
            head_dim: 0,
            max_prefix: 0,
            prefix_len: 0,
            max_beam: 0,
            max_steps: 0,
            prefix_k: Vec::new(),
            prefix_v: Vec::new(),
            dec_k: Vec::new(),
            dec_v: Vec::new(),
            scratch_k: Vec::new(),
            scratch_v: Vec::new(),
        };
        s.ensure_capacity(
            n_layer, n_head, head_dim, max_prefix, prefix_len, max_beam, max_steps,
        );
        s
    }

    /// 按 `order` 重排当前已生成的 `valid_steps` 步解码 KV；前缀完全不动。
    fn reorder(&mut self, order: &[u32], valid_steps: usize) {
        if valid_steps == 0 {
            return;
        }
        let h = self.n_head;
        let d = self.head_dim;
        let max_s = self.max_steps;
        let copy_len = valid_steps * d;
        let head_stride = max_s * d;
        let beam_stride = h * head_stride;

        for layer in 0..self.n_layer {
            let dk = &mut self.dec_k[layer];
            let dv = &mut self.dec_v[layer];
            for (dst_b, &src_b_u32) in order.iter().enumerate() {
                let src_b = src_b_u32 as usize;
                for hi in 0..h {
                    let src_off = src_b * beam_stride + hi * head_stride;
                    let dst_off = dst_b * beam_stride + hi * head_stride;
                    self.scratch_k[dst_off..dst_off + copy_len]
                        .copy_from_slice(&dk[src_off..src_off + copy_len]);
                    self.scratch_v[dst_off..dst_off + copy_len]
                        .copy_from_slice(&dv[src_off..src_off + copy_len]);
                }
            }
            let total = order.len() * beam_stride;
            dk[..total].copy_from_slice(&self.scratch_k[..total]);
            dv[..total].copy_from_slice(&self.scratch_v[..total]);
        }
    }
}

/// 单次束搜索全程复用的工作缓冲，消除循环内全部堆分配。
struct Workspace {
    x: Vec<f32>,
    norm: Vec<f32>,
    qkv: Vec<f32>,
    attn_out: Vec<f32>,
    proj: Vec<f32>,
    fc: Vec<f32>,
    logits: Vec<f32>,
    xq: Vec<i8>,
    xs: Vec<f32>,
}

impl Workspace {
    #[allow(clippy::too_many_arguments)]
    fn ensure_capacity(&mut self, max_m: usize, c: usize, vocab: usize) {
        if self.x.len() < max_m * c {
            self.x.resize(max_m * c, 0.0);
            self.norm.resize(max_m * c, 0.0);
            self.attn_out.resize(max_m * c, 0.0);
            self.proj.resize(max_m * c, 0.0);
        }
        if self.qkv.len() < max_m * 3 * c {
            self.qkv.resize(max_m * 3 * c, 0.0);
        }
        if self.fc.len() < max_m * 4 * c {
            self.fc.resize(max_m * 4 * c, 0.0);
        }
        let log_cap = max_m.min(16) * vocab;
        if self.logits.len() < log_cap {
            self.logits.resize(log_cap, 0.0);
        }
    }

    fn new(max_m: usize, c: usize, vocab: usize) -> Self {
        let mut ws = Self {
            x: Vec::new(),
            norm: Vec::new(),
            qkv: Vec::new(),
            attn_out: Vec::new(),
            proj: Vec::new(),
            fc: Vec::new(),
            logits: Vec::new(),
            xq: Vec::with_capacity(max_m * 4 * c),
            xs: Vec::with_capacity(max_m * 4 * c / 32),
        };
        ws.ensure_capacity(max_m, c, vocab);
        ws
    }
}

/// 单条候选逐位置的合法 token ID 集合（用于教师强制打分时的受约束 `head` 行剪枝）。
pub(crate) type TailAllowed = Option<Vec<Vec<u32>>>;

/// 单条束的一步候选摘要：前 `k` 个 `(token, log_prob)` 与 `<eos>` 的 `log_prob`。
pub(crate) struct BeamTopK {
    pub top: Vec<(u32, f32)>,
    pub eos_lp: f32,
}

/// 纯切片前向会话：持有拆分式 KV 缓存与工作区，Drop 时自动归还缓冲池并保留前缀 KV 供下次 LCP 复用。
pub(crate) struct FastBeamSession<'a> {
    weights: &'a CpuFastWeights,
    buffers: Option<FastBuffers>,
    /// 已写入解码 KV 的步数（`prefill` 后为 0，每调用一次 `step` 加 1）。
    dec_steps: usize,
}

impl Drop for FastBeamSession<'_> {
    fn drop(&mut self) {
        if let Some(buf) = self.buffers.take()
            && let Ok(mut guard) = self.weights.buffers.lock()
        {
            *guard = Some(buf);
        }
    }
}

impl<'a> FastBeamSession<'a> {
    /// 增量跑完整段前缀 `prefix`（复用与上次前缀的最长公共前缀 LCP），
    /// 并直接返回最后一位（`<sep>`）的 Top-K 与 EOS log-prob；
    /// 当 `allowed_rows` 非空时仅对合法 token 子集做 `head` 行剪枝投影。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prefill(
        weights: &'a CpuFastWeights,
        prefix: &[u32],
        max_beam: usize,
        max_steps: usize,
        k: usize,
        allowed_rows: Option<&[u32]>,
        forbidden: &[u32],
        block_eos: bool,
    ) -> (Self, BeamTopK) {
        let cfg = &weights.cfg;
        let c = cfg.n_embd;
        let h = cfg.n_head;
        let d = c / h;
        let t = prefix.len();
        let max_prefix = cfg.context.max(t);
        let vocab = cfg.vocab_size;

        let mut buf = weights
            .buffers
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .unwrap_or_else(|| FastBuffers {
                kv: SplitKvCache::new(cfg.n_layer, h, d, max_prefix, t, max_beam, max_steps.max(1)),
                ws: Workspace::new(t.max(max_beam), c, vocab),
                cached_prefix: Vec::new(),
            });
        let layout_changed =
            buf.kv
                .ensure_capacity(cfg.n_layer, h, d, max_prefix, t, max_beam, max_steps.max(1));
        if layout_changed {
            buf.cached_prefix.clear();
        }

        // 最长公共前缀（至少留最后 1 位，保证产出最后一位的 logits）
        let lcp = buf
            .cached_prefix
            .iter()
            .zip(prefix.iter())
            .take_while(|(a, b)| a == b)
            .count()
            .min(t - 1);
        let new_t = t - lcp;
        buf.ws.ensure_capacity(new_t.max(max_beam), c, vocab);

        let kv = &mut buf.kv;
        let ws = &mut buf.ws;

        // 1. 仅为新增段 prefix[lcp..t] 查词嵌入与位置嵌入
        for (idx, &tok) in prefix[lcp..t].iter().enumerate() {
            let pos_i = lcp + idx;
            let dst = &mut ws.x[idx * c..(idx + 1) * c];
            if (tok as usize) < weights.tok_emb.rows() {
                weights.tok_emb.row_into(tok as usize, dst);
            } else {
                dst.fill(0.0);
            }
            let pos = &weights.pos_emb[pos_i * c..(pos_i + 1) * c];
            for (v, &p) in dst.iter_mut().zip(pos) {
                *v += p;
            }
        }

        // 2. Transformer blocks（只跑 new_t 个新增 token）
        let scale = 1.0 / (d as f32).sqrt();
        for (layer, block) in weights.blocks.iter().enumerate() {
            layer_norm_rows(
                &ws.x[..new_t * c],
                new_t,
                c,
                &block.ln1.gamma,
                &block.ln1.beta,
                &mut ws.norm[..new_t * c],
            );
            block.qkv.forward_into(
                &ws.norm[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.qkv[..new_t * 3 * c],
            );

            prefill_attention_incremental(
                &ws.qkv[..new_t * 3 * c],
                lcp,
                new_t,
                max_prefix,
                h,
                d,
                scale,
                &mut kv.prefix_k[layer],
                &mut kv.prefix_v[layer],
                &mut ws.attn_out[..new_t * c],
            );

            block.attn_proj.forward_into(
                &ws.attn_out[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..new_t * c],
            );
            add_inplace(&mut ws.x[..new_t * c], &ws.proj[..new_t * c]);

            layer_norm_rows(
                &ws.x[..new_t * c],
                new_t,
                c,
                &block.ln2.gamma,
                &block.ln2.beta,
                &mut ws.norm[..new_t * c],
            );
            block.fc.forward_into(
                &ws.norm[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.fc[..new_t * 4 * c],
            );
            gelu_erf_inplace(&mut ws.fc[..new_t * 4 * c]);
            block.mlp_proj.forward_into(
                &ws.fc[..new_t * 4 * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..new_t * c],
            );
            add_inplace(&mut ws.x[..new_t * c], &ws.proj[..new_t * c]);
        }

        // 记录已缓存前缀供下次 LCP 复用
        buf.cached_prefix.clear();
        buf.cached_prefix.extend_from_slice(prefix);

        // 3. 只对最后 1 个 token 做 ln_f + head + 快速 Top-K
        let ws = &mut buf.ws;
        let last_in = &ws.x[(new_t - 1) * c..new_t * c];
        layer_norm_rows(
            last_in,
            1,
            c,
            &weights.ln_f.gamma,
            &weights.ln_f.beta,
            &mut ws.norm[..c],
        );
        let first_top = if let Some(rows) = allowed_rows.filter(|r| !r.is_empty()) {
            let u_len = rows.len();
            if ws.logits.len() < u_len {
                ws.logits.resize(u_len, 0.0);
            }
            let sub = &mut ws.logits[..u_len];
            weights
                .head
                .matmul_rows_into(&ws.norm[..c], 1, rows, &mut ws.xq, &mut ws.xs, sub);
            extract_top_k_from_subset(sub, rows, rows, k)
        } else {
            if ws.logits.len() < vocab {
                ws.logits.resize(vocab, 0.0);
            }
            let first_logits = &mut ws.logits[..vocab];
            weights
                .head
                .matmul_into(&ws.norm[..c], 1, None, &mut ws.xq, &mut ws.xs, first_logits);
            extract_top_k_from_logits(first_logits, k, forbidden, block_eos)
        };

        let session = Self {
            weights,
            buffers: Some(buf),
            dec_steps: 0,
        };
        (session, first_top)
    }

    /// 按 `order` 重排解码段 KV，向前推进一步 `tokens`（长度 = `width <= max_beam`），
    /// 直接在原始 logits 上提取每束的 Top-K 与 `<eos>` log-prob；
    /// 提供 `per_beam_allowed` 时仅对所有束允许 token 的并集计算 `head` 投影（输出层行剪枝）。
    #[allow(clippy::too_many_arguments)]
    pub fn step_top_k(
        &mut self,
        order: &[u32],
        tokens: &[u32],
        k: usize,
        per_beam_allowed: Option<&[Vec<u32>]>,
        forbidden: &[u32],
        block_eos: bool,
    ) -> Vec<BeamTopK> {
        let width = tokens.len();
        let buf = self.buffers.as_mut().expect("buffers present");
        let kv = &mut buf.kv;
        let ws = &mut buf.ws;
        debug_assert_eq!(order.len(), width);
        debug_assert!(width <= kv.max_beam);
        debug_assert!(self.dec_steps < kv.max_steps);

        kv.reorder(order, self.dec_steps);

        let cfg = &self.weights.cfg;
        let c = cfg.n_embd;
        let h = cfg.n_head;
        let d = c / h;
        let vocab = cfg.vocab_size;
        let pos_idx = kv.prefix_len + self.dec_steps;
        let pos = &self.weights.pos_emb[pos_idx * c..(pos_idx + 1) * c];

        // 1. Token + Position embedding
        for (bi, &tok) in tokens.iter().enumerate() {
            let dst = &mut ws.x[bi * c..(bi + 1) * c];
            if (tok as usize) < self.weights.tok_emb.rows() {
                self.weights.tok_emb.row_into(tok as usize, dst);
            } else {
                dst.fill(0.0);
            }
            for (v, &p) in dst.iter_mut().zip(pos) {
                *v += p;
            }
        }

        // 2. Transformer blocks
        let scale = 1.0 / (d as f32).sqrt();
        let step_idx = self.dec_steps;
        let pre_len = kv.prefix_len;
        let max_prefix = kv.max_prefix;
        let max_steps = kv.max_steps;

        for (layer, block) in self.weights.blocks.iter().enumerate() {
            layer_norm_rows(
                &ws.x[..width * c],
                width,
                c,
                &block.ln1.gamma,
                &block.ln1.beta,
                &mut ws.norm[..width * c],
            );
            block.qkv.forward_into(
                &ws.norm[..width * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.qkv[..width * 3 * c],
            );

            decode_attention(
                &ws.qkv[..width * 3 * c],
                width,
                h,
                d,
                max_prefix,
                pre_len,
                step_idx,
                max_steps,
                scale,
                &kv.prefix_k[layer],
                &kv.prefix_v[layer],
                &mut kv.dec_k[layer],
                &mut kv.dec_v[layer],
                &mut ws.attn_out[..width * c],
            );

            block.attn_proj.forward_into(
                &ws.attn_out[..width * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..width * c],
            );
            add_inplace(&mut ws.x[..width * c], &ws.proj[..width * c]);

            layer_norm_rows(
                &ws.x[..width * c],
                width,
                c,
                &block.ln2.gamma,
                &block.ln2.beta,
                &mut ws.norm[..width * c],
            );
            block.fc.forward_into(
                &ws.norm[..width * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.fc[..width * 4 * c],
            );
            gelu_erf_inplace(&mut ws.fc[..width * 4 * c]);
            block.mlp_proj.forward_into(
                &ws.fc[..width * 4 * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..width * c],
            );
            add_inplace(&mut ws.x[..width * c], &ws.proj[..width * c]);
        }

        self.dec_steps += 1;

        // 3. ln_f + head + 并行快速 Top-K（跳过 99% 无效 exp，不写回整行）
        layer_norm_rows(
            &ws.x[..width * c],
            width,
            c,
            &self.weights.ln_f.gamma,
            &self.weights.ln_f.beta,
            &mut ws.norm[..width * c],
        );
        if let Some(allowed_lists) = per_beam_allowed
            && allowed_lists.len() == width
            && allowed_lists.iter().all(|a| !a.is_empty())
        {
            let mut union_rows: Vec<u32> =
                Vec::with_capacity(allowed_lists.iter().map(Vec::len).sum::<usize>().min(vocab));
            for list in allowed_lists {
                union_rows.extend_from_slice(list);
            }
            union_rows.sort_unstable();
            union_rows.dedup();
            let u_len = union_rows.len();
            if ws.logits.len() < width * u_len {
                ws.logits.resize(width * u_len, 0.0);
            }
            let logits = &mut ws.logits[..width * u_len];
            self.weights.head.matmul_rows_into(
                &ws.norm[..width * c],
                width,
                &union_rows,
                &mut ws.xq,
                &mut ws.xs,
                logits,
            );
            return (0..width)
                .map(|bi| {
                    let row = &logits[bi * u_len..(bi + 1) * u_len];
                    extract_top_k_from_subset(row, &union_rows, &allowed_lists[bi], k)
                })
                .collect();
        }
        if ws.logits.len() < width * vocab {
            ws.logits.resize(width * vocab, 0.0);
        }
        let logits = &mut ws.logits[..width * vocab];
        self.weights.head.matmul_into(
            &ws.norm[..width * c],
            width,
            None,
            &mut ws.xq,
            &mut ws.xs,
            logits,
        );
        logits
            .par_chunks_mut(vocab)
            .map(|row| extract_top_k_from_logits(row, k, forbidden, block_eos))
            .collect()
    }

    /// 复用已缓存前缀 KV（100% LCP 命中时零前缀开销），教师强制计算每条 `tail` 的准确 log 概率：
    /// 输入为 `[prefix[last], tail[0], ...]`，目标为 `[tail[0], ..., tail[L-1]]`（`include_eos` 为真时再加 `<eos>`）。
    /// 与束搜索共用同一份 Q8 权重和数值口径，分值可直接对比融合。
    pub(super) fn score_after_prefix(
        weights: &'a CpuFastWeights,
        prefix: &[u32],
        tails: &[&[u32]],
        include_eos: bool,
        per_tail_allowed: Option<&[TailAllowed]>,
    ) -> Vec<f64> {
        if tails.is_empty() || prefix.is_empty() {
            return Vec::new();
        }
        let cfg = &weights.cfg;
        let c = cfg.n_embd;
        let h = cfg.n_head;
        let d = c / h;
        let vocab = cfg.vocab_size;
        let stem_len = prefix.len() - 1;
        let sep_tok = prefix[stem_len];
        let max_tail = tails.iter().map(|t| t.len()).max().unwrap_or(0);
        let max_seq = max_tail + usize::from(include_eos);
        let max_prefix = cfg.context.max(stem_len + max_seq.max(1));

        let mut buf = weights
            .buffers
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .unwrap_or_else(|| FastBuffers {
                kv: SplitKvCache::new(cfg.n_layer, h, d, max_prefix, stem_len, 1, 1),
                ws: Workspace::new(stem_len.max(max_seq).max(1), c, vocab),
                cached_prefix: Vec::new(),
            });
        let layout_changed = buf
            .kv
            .ensure_capacity(cfg.n_layer, h, d, max_prefix, stem_len, 1, 1);
        if layout_changed {
            buf.cached_prefix.clear();
        }

        // 1. 先确保 prefix[..stem_len] 已在 prefix_k/v 中（紧跟束搜索调用时 lcp == stem_len，零计算）
        let stem = &prefix[..stem_len];
        let lcp = buf
            .cached_prefix
            .iter()
            .zip(stem.iter())
            .take_while(|(a, b)| a == b)
            .count();
        let scale = 1.0 / (d as f32).sqrt();
        if lcp < stem_len {
            let new_t = stem_len - lcp;
            buf.ws.ensure_capacity(new_t, c, vocab);
            Self::run_incremental_blocks(
                weights,
                &mut buf.kv,
                &mut buf.ws,
                &stem[lcp..stem_len],
                lcp,
                max_prefix,
                scale,
            );
            buf.cached_prefix.clear();
            buf.cached_prefix.extend_from_slice(stem);
        } else {
            // 保留 stem_len 以内的缓存，后面 [stem_len..] 将被逐条 tail 覆写
            buf.cached_prefix.truncate(stem_len);
        }

        // 2. 逐条 tail 在只读 stem KV 后跑一次因果前向（m = tail.len() + include_eos）
        let mut results = Vec::with_capacity(tails.len());
        let mut seq_tokens: Vec<u32> = Vec::with_capacity(max_seq);
        for (tail_idx, tail) in tails.iter().enumerate() {
            if tail.is_empty() && !include_eos {
                results.push(0.0);
                continue;
            }
            seq_tokens.clear();
            seq_tokens.push(sep_tok);
            let feed_len = if include_eos {
                tail.len()
            } else {
                tail.len().saturating_sub(1)
            };
            seq_tokens.extend_from_slice(&tail[..feed_len]);
            let seq_len = seq_tokens.len();
            if stem_len + seq_len > cfg.context {
                results.push(f64::NEG_INFINITY);
                continue;
            }
            buf.ws.ensure_capacity(seq_len, c, vocab);
            Self::run_incremental_blocks(
                weights,
                &mut buf.kv,
                &mut buf.ws,
                &seq_tokens,
                stem_len,
                max_prefix,
                scale,
            );

            let ws = &mut buf.ws;
            layer_norm_rows(
                &ws.x[..seq_len * c],
                seq_len,
                c,
                &weights.ln_f.gamma,
                &weights.ln_f.beta,
                &mut ws.norm[..seq_len * c],
            );

            let allowed_pos = per_tail_allowed
                .and_then(|all| all.get(tail_idx))
                .and_then(|opt| opt.as_ref())
                .filter(|pos_lists| {
                    pos_lists.len() == seq_len && pos_lists.iter().all(|l| !l.is_empty())
                });

            if let Some(pos_lists) = allowed_pos {
                let mut union_rows: Vec<u32> = Vec::new();
                for list in pos_lists {
                    union_rows.extend_from_slice(list);
                }
                union_rows.sort_unstable();
                union_rows.dedup();
                let u_len = union_rows.len();
                if ws.logits.len() < seq_len * u_len {
                    ws.logits.resize(seq_len * u_len, 0.0);
                }
                let logits = &mut ws.logits[..seq_len * u_len];
                weights.head.matmul_rows_into(
                    &ws.norm[..seq_len * c],
                    seq_len,
                    &union_rows,
                    &mut ws.xq,
                    &mut ws.xs,
                    logits,
                );
                let mut total_lp = 0.0f64;
                for (pos, &target) in tail.iter().enumerate() {
                    let row = &logits[pos * u_len..(pos + 1) * u_len];
                    total_lp += log_prob_of_token_subset(row, &union_rows, &pos_lists[pos], target);
                }
                if include_eos {
                    let pos = tail.len();
                    let row = &logits[pos * u_len..(pos + 1) * u_len];
                    total_lp += log_prob_of_token_subset(row, &union_rows, &pos_lists[pos], EOS);
                }
                results.push(total_lp);
            } else {
                if ws.logits.len() < seq_len * vocab {
                    ws.logits.resize(seq_len * vocab, 0.0);
                }
                let logits = &mut ws.logits[..seq_len * vocab];
                weights.head.matmul_into(
                    &ws.norm[..seq_len * c],
                    seq_len,
                    None,
                    &mut ws.xq,
                    &mut ws.xs,
                    logits,
                );

                let mut total_lp = 0.0f64;
                for (pos, &target) in tail.iter().enumerate() {
                    let row = &logits[pos * vocab..(pos + 1) * vocab];
                    total_lp += log_prob_of_token(row, target);
                }
                if include_eos {
                    let row = &logits[tail.len() * vocab..(tail.len() + 1) * vocab];
                    total_lp += log_prob_of_token(row, EOS);
                }
                results.push(total_lp);
            }
        }

        if let Ok(mut guard) = weights.buffers.lock() {
            *guard = Some(buf);
        }
        results
    }

    #[allow(clippy::too_many_arguments)]
    fn run_incremental_blocks(
        weights: &CpuFastWeights,
        kv: &mut SplitKvCache,
        ws: &mut Workspace,
        tokens: &[u32],
        lcp: usize,
        max_prefix: usize,
        scale: f32,
    ) {
        let c = weights.cfg.n_embd;
        let h = weights.cfg.n_head;
        let d = c / h;
        let new_t = tokens.len();
        for (idx, &tok) in tokens.iter().enumerate() {
            let pos_i = lcp + idx;
            let dst = &mut ws.x[idx * c..(idx + 1) * c];
            if (tok as usize) < weights.tok_emb.rows() {
                weights.tok_emb.row_into(tok as usize, dst);
            } else {
                dst.fill(0.0);
            }
            let pos = &weights.pos_emb[pos_i * c..(pos_i + 1) * c];
            for (v, &p) in dst.iter_mut().zip(pos) {
                *v += p;
            }
        }
        for (layer, block) in weights.blocks.iter().enumerate() {
            layer_norm_rows(
                &ws.x[..new_t * c],
                new_t,
                c,
                &block.ln1.gamma,
                &block.ln1.beta,
                &mut ws.norm[..new_t * c],
            );
            block.qkv.forward_into(
                &ws.norm[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.qkv[..new_t * 3 * c],
            );
            prefill_attention_incremental(
                &ws.qkv[..new_t * 3 * c],
                lcp,
                new_t,
                max_prefix,
                h,
                d,
                scale,
                &mut kv.prefix_k[layer],
                &mut kv.prefix_v[layer],
                &mut ws.attn_out[..new_t * c],
            );
            block.attn_proj.forward_into(
                &ws.attn_out[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..new_t * c],
            );
            add_inplace(&mut ws.x[..new_t * c], &ws.proj[..new_t * c]);

            layer_norm_rows(
                &ws.x[..new_t * c],
                new_t,
                c,
                &block.ln2.gamma,
                &block.ln2.beta,
                &mut ws.norm[..new_t * c],
            );
            block.fc.forward_into(
                &ws.norm[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.fc[..new_t * 4 * c],
            );
            gelu_erf_inplace(&mut ws.fc[..new_t * 4 * c]);
            block.mlp_proj.forward_into(
                &ws.fc[..new_t * 4 * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..new_t * c],
            );
            add_inplace(&mut ws.x[..new_t * c], &ws.proj[..new_t * c]);
        }
    }
}

/// 计算单行原始 logits 中目标 token 的 log_softmax（与 `extract_top_k_from_logits` 同阈值裁剪）。
fn log_prob_of_token(row: &[f32], target: u32) -> f64 {
    let mut max_v = f32::NEG_INFINITY;
    for &v in row {
        if v > max_v {
            max_v = v;
        }
    }
    let threshold = max_v - 18.0;
    let mut sum = 0.0f32;
    for &v in row {
        if v > threshold {
            sum += (v - max_v).exp();
        }
    }
    let lse = max_v + sum.ln();
    row.get(target as usize)
        .map_or(f64::NEG_INFINITY, |&v| f64::from(v - lse))
}

/// 在行剪枝后的 logits 子集 `row`（与升序 `union_rows` 一一对应）上，仅对本束升序子集 `allowed`
/// 计算精确受约束 `log_softmax` 并挑出 Top-K 与 `EOS` log-prob（双指针线性扫描，O(|union_rows|)）。
fn extract_top_k_from_subset(
    row: &[f32],
    union_rows: &[u32],
    allowed: &[u32],
    k: usize,
) -> BeamTopK {
    let mut max_v = f32::NEG_INFINITY;
    let mut ui = 0;
    let mut ai = 0;
    while ui < union_rows.len() && ai < allowed.len() {
        let u = union_rows[ui];
        let a = allowed[ai];
        if u == a {
            let v = row[ui];
            if v > max_v {
                max_v = v;
            }
            ui += 1;
            ai += 1;
        } else if u < a {
            ui += 1;
        } else {
            ai += 1;
        }
    }
    if !max_v.is_finite() {
        return BeamTopK {
            top: Vec::new(),
            eos_lp: f32::NEG_INFINITY,
        };
    }

    let threshold = max_v - 18.0;
    let mut sum = 0.0f32;
    let mut eos_logit = f32::NEG_INFINITY;
    let mut best: Vec<(u32, f32)> = Vec::with_capacity(k + 1);
    ui = 0;
    ai = 0;
    while ui < union_rows.len() && ai < allowed.len() {
        let u = union_rows[ui];
        let a = allowed[ai];
        if u == a {
            let v = row[ui];
            if v > threshold {
                sum += (v - max_v).exp();
            }
            if u == EOS {
                eos_logit = v;
            }
            if best.len() < k {
                best.push((u, v));
                if best.len() == k {
                    best.sort_by(|x, y| y.1.total_cmp(&x.1));
                }
            } else if v > best[k - 1].1 {
                best[k - 1] = (u, v);
                best.sort_by(|x, y| y.1.total_cmp(&x.1));
            }
            ui += 1;
            ai += 1;
        } else if u < a {
            ui += 1;
        } else {
            ai += 1;
        }
    }
    if best.len() < k {
        best.sort_by(|x, y| y.1.total_cmp(&x.1));
    }
    let lse = max_v + sum.ln();
    for (_, score) in &mut best {
        *score -= lse;
    }
    let eos_lp = if eos_logit.is_finite() {
        eos_logit - lse
    } else {
        f32::NEG_INFINITY
    };
    BeamTopK { top: best, eos_lp }
}

/// 在行剪枝后的子集 `row` 上，按本位置合法子集 `allowed` 计算 `target` 的受约束 log_softmax。
fn log_prob_of_token_subset(row: &[f32], union_rows: &[u32], allowed: &[u32], target: u32) -> f64 {
    let mut max_v = f32::NEG_INFINITY;
    let mut target_v = f32::NEG_INFINITY;
    let mut ui = 0;
    let mut ai = 0;
    while ui < union_rows.len() && ai < allowed.len() {
        let u = union_rows[ui];
        let a = allowed[ai];
        if u == a {
            let v = row[ui];
            if v > max_v {
                max_v = v;
            }
            if u == target {
                target_v = v;
            }
            ui += 1;
            ai += 1;
        } else if u < a {
            ui += 1;
        } else {
            ai += 1;
        }
    }
    if !target_v.is_finite() || !max_v.is_finite() {
        return f64::NEG_INFINITY;
    }
    let threshold = max_v - 18.0;
    let mut sum = 0.0f32;
    ui = 0;
    ai = 0;
    while ui < union_rows.len() && ai < allowed.len() {
        let u = union_rows[ui];
        let a = allowed[ai];
        if u == a {
            let v = row[ui];
            if v > threshold {
                sum += (v - max_v).exp();
            }
            ui += 1;
            ai += 1;
        } else if u < a {
            ui += 1;
        } else {
            ai += 1;
        }
    }
    let lse = max_v + sum.ln();
    f64::from(target_v - lse)
}

/// 在单行原始 logits 上直接计算 `lse`（跳过 `< max - 18.0` 的极小项，`exp(-18) ≈ 1.5e-8`）
/// 并挑出前 `k` 个合法 token 的 log-prob（仅对胜出的 `k` 个减 `lse`，避免写回整行）。
fn extract_top_k_from_logits(
    row: &mut [f32],
    k: usize,
    forbidden: &[u32],
    block_eos: bool,
) -> BeamTopK {
    let mut max_v = f32::NEG_INFINITY;
    for &v in row.iter() {
        if v > max_v {
            max_v = v;
        }
    }
    let threshold = max_v - 18.0;
    let mut sum = 0.0f32;
    for &v in row.iter() {
        if v > threshold {
            sum += (v - max_v).exp();
        }
    }
    let lse = max_v + sum.ln();
    let eos_lp = row
        .get(EOS as usize)
        .map_or(f32::NEG_INFINITY, |&v| v - lse);

    for &tok in forbidden {
        if let Some(slot) = row.get_mut(tok as usize) {
            *slot = f32::NEG_INFINITY;
        }
    }
    if block_eos && let Some(slot) = row.get_mut(EOS as usize) {
        *slot = f32::NEG_INFINITY;
    }

    let mut best: Vec<(u32, f32)> = Vec::with_capacity(k + 1);
    for (token, &logit) in row.iter().enumerate() {
        if best.len() < k {
            best.push((token as u32, logit));
            if best.len() == k {
                best.sort_by(|a, b| b.1.total_cmp(&a.1));
            }
        } else if logit > best[k - 1].1 {
            best[k - 1] = (token as u32, logit);
            best.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
    }
    if best.len() < k {
        best.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    for (_, score) in &mut best {
        *score -= lse;
    }
    BeamTopK { top: best, eos_lp }
}

#[inline]
fn add_inplace(dst: &mut [f32], src: &[f32]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: 已检测 AVX2，dst 与 src 等长
        unsafe { add_inplace_avx2(dst, src) };
        return;
    }
    for (d, &s) in dst.iter_mut().zip(src) {
        *d += s;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn add_inplace_avx2(dst: &mut [f32], src: &[f32]) {
    use std::arch::x86_64::{_mm256_add_ps, _mm256_loadu_ps, _mm256_storeu_ps};
    let n = dst.len();
    let mut i = 0;
    while i + 16 <= n {
        // SAFETY: i + 16 <= n
        unsafe {
            let a0 = _mm256_loadu_ps(dst.as_ptr().add(i));
            let b0 = _mm256_loadu_ps(src.as_ptr().add(i));
            let a1 = _mm256_loadu_ps(dst.as_ptr().add(i + 8));
            let b1 = _mm256_loadu_ps(src.as_ptr().add(i + 8));
            _mm256_storeu_ps(dst.as_mut_ptr().add(i), _mm256_add_ps(a0, b0));
            _mm256_storeu_ps(dst.as_mut_ptr().add(i + 8), _mm256_add_ps(a1, b1));
        }
        i += 16;
    }
    while i < n {
        // SAFETY: i < n
        unsafe { *dst.get_unchecked_mut(i) += *src.get_unchecked(i) };
        i += 1;
    }
}

fn layer_norm_rows(x: &[f32], m: usize, c: usize, gamma: &[f32], beta: &[f32], out: &mut [f32]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
        // SAFETY: 已检测 AVX2 + FMA
        unsafe { layer_norm_rows_avx2(x, m, c, gamma, beta, out) };
        return;
    }
    let inv_c = 1.0 / c as f32;
    for row in 0..m {
        let src = &x[row * c..(row + 1) * c];
        let dst = &mut out[row * c..(row + 1) * c];
        let mut sum = 0.0f32;
        for &v in src {
            sum += v;
        }
        let mean = sum * inv_c;
        let mut var = 0.0f32;
        for &v in src {
            let diff = v - mean;
            var += diff * diff;
        }
        let inv_std = 1.0 / (var * inv_c + 1e-5).sqrt();
        for i in 0..c {
            dst[i] = (src[i] - mean) * inv_std * gamma[i] + beta[i];
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn layer_norm_rows_avx2(
    x: &[f32],
    m: usize,
    c: usize,
    gamma: &[f32],
    beta: &[f32],
    out: &mut [f32],
) {
    use std::arch::x86_64::{
        _mm256_add_ps, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_set1_ps,
        _mm256_setzero_ps, _mm256_storeu_ps, _mm256_sub_ps,
    };
    let inv_c = 1.0 / c as f32;
    for row in 0..m {
        let src = &x[row * c..(row + 1) * c];
        let dst = &mut out[row * c..(row + 1) * c];
        let mut acc0 = _mm256_setzero_ps();
        let mut acc1 = _mm256_setzero_ps();
        let mut i = 0;
        while i + 16 <= c {
            // SAFETY: i + 16 <= c
            unsafe {
                acc0 = _mm256_add_ps(acc0, _mm256_loadu_ps(src.as_ptr().add(i)));
                acc1 = _mm256_add_ps(acc1, _mm256_loadu_ps(src.as_ptr().add(i + 8)));
            }
            i += 16;
        }
        let mut sum = hsum256_avx2(_mm256_add_ps(acc0, acc1));
        while i < c {
            // SAFETY: i < c
            unsafe { sum += *src.get_unchecked(i) };
            i += 1;
        }
        let mean = sum * inv_c;
        let vmean = _mm256_set1_ps(mean);

        let mut var0 = _mm256_setzero_ps();
        let mut var1 = _mm256_setzero_ps();
        i = 0;
        while i + 16 <= c {
            // SAFETY: i + 16 <= c
            unsafe {
                let d0 = _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i)), vmean);
                let d1 = _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i + 8)), vmean);
                var0 = _mm256_fmadd_ps(d0, d0, var0);
                var1 = _mm256_fmadd_ps(d1, d1, var1);
            }
            i += 16;
        }
        let mut var = hsum256_avx2(_mm256_add_ps(var0, var1));
        while i < c {
            // SAFETY: i < c
            unsafe {
                let d = *src.get_unchecked(i) - mean;
                var += d * d;
            }
            i += 1;
        }
        let inv_std = 1.0 / (var * inv_c + 1e-5).sqrt();
        let vinv = _mm256_set1_ps(inv_std);
        i = 0;
        while i + 8 <= c {
            // SAFETY: i + 8 <= c
            unsafe {
                let d = _mm256_mul_ps(
                    _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i)), vmean),
                    vinv,
                );
                let g = _mm256_loadu_ps(gamma.as_ptr().add(i));
                let b = _mm256_loadu_ps(beta.as_ptr().add(i));
                _mm256_storeu_ps(dst.as_mut_ptr().add(i), _mm256_fmadd_ps(d, g, b));
            }
            i += 8;
        }
        while i < c {
            // SAFETY: i < c
            unsafe {
                *dst.get_unchecked_mut(i) =
                    (*src.get_unchecked(i) - mean) * inv_std * *gamma.get_unchecked(i)
                        + *beta.get_unchecked(i);
            }
            i += 1;
        }
    }
}

#[inline]
fn gelu_erf_chunk(values: &mut [f32]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
        // SAFETY: 已检测 AVX2 + FMA
        unsafe { gelu_erf_chunk_avx2(values) };
        return;
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: aarch64 必带 NEON
        unsafe { gelu_erf_chunk_neon(values) };
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        const INV_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
        for v in values.iter_mut() {
            let x = *v;
            let z = (x * INV_SQRT_2).abs();
            let t = 1.0 / (1.0 + 0.3275911 * z);
            let poly = t
                * (0.254_829_6
                    + t * (-0.284_496_72
                        + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let erf_abs = 1.0 - poly * (-z * z).exp();
            let erf = if x < 0.0 { -erf_abs } else { erf_abs };
            *v = 0.5 * x * (1.0 + erf);
        }
    }
}

/// ARM64 NEON 4 路向量化 `gelu_erf`（同 AVX2 的 5 阶极小极大展开，精度 `< 1e-6`）。
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn gelu_erf_chunk_neon(values: &mut [f32]) {
    use std::arch::aarch64::{
        vabsq_f32, vaddq_f32, vaddq_s32, vandq_u32, vcvtnq_s32_f32, vcvtq_f32_s32, vdivq_f32,
        vdupq_n_f32, vdupq_n_s32, vdupq_n_u32, vfmaq_f32, vfmsq_f32, vld1q_f32, vminq_f32,
        vmulq_f32, vnegq_f32, vorrq_u32, vreinterpretq_f32_s32, vreinterpretq_f32_u32,
        vreinterpretq_u32_f32, vshlq_n_s32, vst1q_f32,
    };
    const INV_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let sign_mask = vdupq_n_u32(0x8000_0000);
    let inv_sqrt2 = vdupq_n_f32(INV_SQRT_2);
    let one = vdupq_n_f32(1.0);
    let half = vdupq_n_f32(0.5);
    let p_k = vdupq_n_f32(0.327_591_1);
    let a1 = vdupq_n_f32(0.254_829_6);
    let a2 = vdupq_n_f32(-0.284_496_72);
    let a3 = vdupq_n_f32(1.421_413_8);
    let a4 = vdupq_n_f32(-1.453_152_1);
    let a5 = vdupq_n_f32(1.061_405_4);
    let clamp_y = vdupq_n_f32(18.0);
    let neg_inv_ln2 = vdupq_n_f32(-std::f32::consts::LOG2_E);
    let ln2_hi = vdupq_n_f32(0.693_145_75);
    let ln2_lo = vdupq_n_f32(1.428_606_8e-6);
    let c2 = vdupq_n_f32(0.5);
    let c3 = vdupq_n_f32(0.166_666_67);
    let c4 = vdupq_n_f32(0.041_666_668);
    let c5 = vdupq_n_f32(0.008_333_334);
    let c6 = vdupq_n_f32(0.001_388_888_9);
    let bias127 = vdupq_n_s32(127);

    let n = values.len();
    let mut i = 0;
    while i + 4 <= n {
        unsafe {
            let x = vld1q_f32(values.as_ptr().add(i));
            let sign_x = vandq_u32(vreinterpretq_u32_f32(x), sign_mask);
            let z = vmulq_f32(vabsq_f32(x), inv_sqrt2);
            let t = vdivq_f32(one, vfmaq_f32(one, p_k, z));
            let mut poly = vfmaq_f32(a4, a5, t);
            poly = vfmaq_f32(a3, poly, t);
            poly = vfmaq_f32(a2, poly, t);
            poly = vfmaq_f32(a1, poly, t);
            poly = vmulq_f32(poly, t);

            let y = vminq_f32(vmulq_f32(z, z), clamp_y);
            let ki = vcvtnq_s32_f32(vmulq_f32(y, neg_inv_ln2));
            let kf = vcvtq_f32_s32(ki);
            let r = vfmsq_f32(vfmsq_f32(vnegq_f32(y), kf, ln2_hi), kf, ln2_lo);
            let mut ep = vfmaq_f32(c5, c6, r);
            ep = vfmaq_f32(c4, ep, r);
            ep = vfmaq_f32(c3, ep, r);
            ep = vfmaq_f32(c2, ep, r);
            ep = vfmaq_f32(one, ep, r);
            ep = vfmaq_f32(one, ep, r);
            let pow2k = vreinterpretq_f32_s32(vshlq_n_s32::<23>(vaddq_s32(ki, bias127)));
            let exp_neg_zz = vmulq_f32(ep, pow2k);

            let erf_abs = vfmsq_f32(one, poly, exp_neg_zz);
            let erf = vreinterpretq_f32_u32(vorrq_u32(vreinterpretq_u32_f32(erf_abs), sign_x));
            let res = vmulq_f32(vmulq_f32(half, x), vaddq_f32(one, erf));
            vst1q_f32(values.as_mut_ptr().add(i), res);
        }
        i += 4;
    }
    while i < n {
        unsafe {
            let x = *values.get_unchecked(i);
            let z = (x * INV_SQRT_2).abs();
            let t = 1.0 / (1.0 + 0.327_591_1 * z);
            let poly = t
                * (0.254_829_6
                    + t * (-0.284_496_72
                        + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let erf_abs = 1.0 - poly * (-z * z).exp();
            let erf = if x < 0.0 { -erf_abs } else { erf_abs };
            *values.get_unchecked_mut(i) = 0.5 * x * (1.0 + erf);
        }
        i += 1;
    }
}

/// AVX2+FMA 向量化 `gelu_erf`（用 5 阶极小极大展开替代标量 CRT `expf()`，精度 `< 1e-6`）。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn gelu_erf_chunk_avx2(values: &mut [f32]) {
    use std::arch::x86_64::{
        _MM_FROUND_NO_EXC, _MM_FROUND_TO_NEAREST_INT, _mm256_add_epi32, _mm256_add_ps,
        _mm256_and_ps, _mm256_andnot_ps, _mm256_castsi256_ps, _mm256_cvtps_epi32, _mm256_div_ps,
        _mm256_fmadd_ps, _mm256_fnmadd_ps, _mm256_loadu_ps, _mm256_min_ps, _mm256_mul_ps,
        _mm256_or_ps, _mm256_round_ps, _mm256_set1_epi32, _mm256_set1_ps, _mm256_slli_epi32,
        _mm256_storeu_ps, _mm256_sub_ps,
    };
    const INV_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let sign_mask = _mm256_set1_ps(-0.0);
    let inv_sqrt2 = _mm256_set1_ps(INV_SQRT_2);
    let one = _mm256_set1_ps(1.0);
    let half = _mm256_set1_ps(0.5);
    let p_k = _mm256_set1_ps(0.327_591_1);
    let a1 = _mm256_set1_ps(0.254_829_6);
    let a2 = _mm256_set1_ps(-0.284_496_72);
    let a3 = _mm256_set1_ps(1.421_413_8);
    let a4 = _mm256_set1_ps(-1.453_152_1);
    let a5 = _mm256_set1_ps(1.061_405_4);
    let clamp_y = _mm256_set1_ps(18.0);
    let neg_inv_ln2 = _mm256_set1_ps(-std::f32::consts::LOG2_E);
    let ln2_hi = _mm256_set1_ps(0.693_145_75);
    let ln2_lo = _mm256_set1_ps(1.428_606_8e-6);
    let c2 = _mm256_set1_ps(0.5);
    let c3 = _mm256_set1_ps(0.166_666_67);
    let c4 = _mm256_set1_ps(0.041_666_668);
    let c5 = _mm256_set1_ps(0.008_333_334);
    let c6 = _mm256_set1_ps(0.001_388_888_9);
    let bias127 = _mm256_set1_epi32(127);

    let n = values.len();
    let mut i = 0;
    while i + 8 <= n {
        // SAFETY: i + 8 <= n
        unsafe {
            let x = _mm256_loadu_ps(values.as_ptr().add(i));
            let sign_x = _mm256_and_ps(x, sign_mask);
            let z = _mm256_mul_ps(_mm256_andnot_ps(sign_mask, x), inv_sqrt2);
            let t = _mm256_div_ps(one, _mm256_fmadd_ps(p_k, z, one));
            let mut poly = _mm256_fmadd_ps(a5, t, a4);
            poly = _mm256_fmadd_ps(poly, t, a3);
            poly = _mm256_fmadd_ps(poly, t, a2);
            poly = _mm256_fmadd_ps(poly, t, a1);
            poly = _mm256_mul_ps(poly, t);

            // exp(-min(z*z, 18.0))
            let y = _mm256_min_ps(_mm256_mul_ps(z, z), clamp_y);
            let kf = _mm256_round_ps::<{ _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC }>(
                _mm256_mul_ps(y, neg_inv_ln2),
            );
            let r = _mm256_fnmadd_ps(
                kf,
                ln2_lo,
                _mm256_fnmadd_ps(kf, ln2_hi, _mm256_sub_ps(_mm256_set1_ps(0.0), y)),
            );
            let mut ep = _mm256_fmadd_ps(c6, r, c5);
            ep = _mm256_fmadd_ps(ep, r, c4);
            ep = _mm256_fmadd_ps(ep, r, c3);
            ep = _mm256_fmadd_ps(ep, r, c2);
            ep = _mm256_fmadd_ps(ep, r, one);
            ep = _mm256_fmadd_ps(ep, r, one);
            let pow2k = _mm256_castsi256_ps(_mm256_slli_epi32::<23>(_mm256_add_epi32(
                _mm256_cvtps_epi32(kf),
                bias127,
            )));
            let exp_neg_zz = _mm256_mul_ps(ep, pow2k);

            let erf_abs = _mm256_fnmadd_ps(poly, exp_neg_zz, one);
            let erf = _mm256_or_ps(erf_abs, sign_x);
            let res = _mm256_mul_ps(_mm256_mul_ps(half, x), _mm256_add_ps(one, erf));
            _mm256_storeu_ps(values.as_mut_ptr().add(i), res);
        }
        i += 8;
    }
    while i < n {
        // SAFETY: i < n
        unsafe {
            let x = *values.get_unchecked(i);
            let z = (x * INV_SQRT_2).abs();
            let t = 1.0 / (1.0 + 0.327_591_1 * z);
            let poly = t
                * (0.254_829_6
                    + t * (-0.284_496_72
                        + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let erf_abs = 1.0 - poly * (-z * z).exp();
            let erf = if x < 0.0 { -erf_abs } else { erf_abs };
            *values.get_unchecked_mut(i) = 0.5 * x * (1.0 + erf);
        }
        i += 1;
    }
}

/// 精确 `gelu_erf(x) = 0.5 * x * (1 + erf(x / sqrt(2)))`，大数据量（prefill）时自动并行。
pub(crate) fn gelu_erf_inplace(values: &mut [f32]) {
    if values.len() >= 16384 {
        values.par_chunks_mut(4096).for_each(gelu_erf_chunk);
    } else {
        gelu_erf_chunk(values);
    }
}

#[inline]
pub(crate) fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: aarch64 标配 NEON，a 与 b 等长
        unsafe { dot_f32_neon(a, b) }
    }
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY: 已检测 AVX2 + FMA，a 与 b 等长
            return unsafe { dot_f32_avx2(a, b) };
        }
        dot_f32_scalar(a, b)
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        dot_f32_scalar(a, b)
    }
}

#[cfg(not(target_arch = "aarch64"))]
#[inline]
fn dot_f32_scalar(a: &[f32], b: &[f32]) -> f32 {
    let mut s0 = 0.0f32;
    let mut s1 = 0.0f32;
    let mut s2 = 0.0f32;
    let mut s3 = 0.0f32;
    let n = a.len();
    let mut i = 0;
    while i + 4 <= n {
        s0 += a[i] * b[i];
        s1 += a[i + 1] * b[i + 1];
        s2 += a[i + 2] * b[i + 2];
        s3 += a[i + 3] * b[i + 3];
        i += 4;
    }
    let mut sum = (s0 + s1) + (s2 + s3);
    while i < n {
        sum += a[i] * b[i];
        i += 1;
    }
    sum
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
fn hsum256_avx2(v: std::arch::x86_64::__m256) -> f32 {
    use std::arch::x86_64::{
        _mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_movehl_ps, _mm_shuffle_ps,
        _mm256_castps256_ps128, _mm256_extractf128_ps,
    };
    let low = _mm256_castps256_ps128(v);
    let high = _mm256_extractf128_ps(v, 1);
    let quad = _mm_add_ps(low, high);
    let pair = _mm_add_ps(quad, _mm_movehl_ps(quad, quad));
    let single = _mm_add_ss(pair, _mm_shuffle_ps(pair, pair, 0b01));
    _mm_cvtss_f32(single)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn dot_f32_avx2(a: &[f32], b: &[f32]) -> f32 {
    use std::arch::x86_64::{_mm256_add_ps, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_setzero_ps};
    let n = a.len();
    let mut acc0 = _mm256_setzero_ps();
    let mut acc1 = _mm256_setzero_ps();
    let mut i = 0;
    while i + 16 <= n {
        // SAFETY: i + 16 <= n == a.len() == b.len()
        unsafe {
            acc0 = _mm256_fmadd_ps(
                _mm256_loadu_ps(a.as_ptr().add(i)),
                _mm256_loadu_ps(b.as_ptr().add(i)),
                acc0,
            );
            acc1 = _mm256_fmadd_ps(
                _mm256_loadu_ps(a.as_ptr().add(i + 8)),
                _mm256_loadu_ps(b.as_ptr().add(i + 8)),
                acc1,
            );
        }
        i += 16;
    }
    let mut sum = hsum256_avx2(_mm256_add_ps(acc0, acc1));
    while i < n {
        // SAFETY: i < n
        unsafe { sum += *a.get_unchecked(i) * *b.get_unchecked(i) };
        i += 1;
    }
    sum
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn dot_f32_neon(a: &[f32], b: &[f32]) -> f32 {
    use std::arch::aarch64::{vaddq_f32, vaddvq_f32, vdupq_n_f32, vfmaq_f32, vld1q_f32};
    let n = a.len();
    let mut acc0 = vdupq_n_f32(0.0);
    let mut acc1 = vdupq_n_f32(0.0);
    let mut i = 0;
    while i + 8 <= n {
        // SAFETY: i + 8 <= n == a.len() == b.len()
        unsafe {
            acc0 = vfmaq_f32(
                acc0,
                vld1q_f32(a.as_ptr().add(i)),
                vld1q_f32(b.as_ptr().add(i)),
            );
            acc1 = vfmaq_f32(
                acc1,
                vld1q_f32(a.as_ptr().add(i + 4)),
                vld1q_f32(b.as_ptr().add(i + 4)),
            );
        }
        i += 8;
    }
    let mut sum = vaddvq_f32(vaddq_f32(acc0, acc1));
    while i < n {
        // SAFETY: i < n
        unsafe { sum += *a.get_unchecked(i) * *b.get_unchecked(i) };
        i += 1;
    }
    sum
}

#[inline]
pub(crate) fn axpy_f32(dst: &mut [f32], src: &[f32], weight: f32) {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: aarch64 标配 NEON，dst 与 src 等长
        unsafe { axpy_f32_neon(dst, src, weight) }
    }
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY: 已检测 AVX2 + FMA，dst 与 src 等长
            unsafe { axpy_f32_avx2(dst, src, weight) };
            return;
        }
        for (d, &s) in dst.iter_mut().zip(src) {
            *d += weight * s;
        }
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        for (d, &s) in dst.iter_mut().zip(src) {
            *d += weight * s;
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn axpy_f32_avx2(dst: &mut [f32], src: &[f32], weight: f32) {
    use std::arch::x86_64::{_mm256_fmadd_ps, _mm256_loadu_ps, _mm256_set1_ps, _mm256_storeu_ps};
    let n = dst.len();
    let vw = _mm256_set1_ps(weight);
    let mut i = 0;
    while i + 16 <= n {
        // SAFETY: i + 16 <= n == dst.len() == src.len()
        unsafe {
            let d0 = _mm256_fmadd_ps(
                _mm256_loadu_ps(src.as_ptr().add(i)),
                vw,
                _mm256_loadu_ps(dst.as_ptr().add(i)),
            );
            let d1 = _mm256_fmadd_ps(
                _mm256_loadu_ps(src.as_ptr().add(i + 8)),
                vw,
                _mm256_loadu_ps(dst.as_ptr().add(i + 8)),
            );
            _mm256_storeu_ps(dst.as_mut_ptr().add(i), d0);
            _mm256_storeu_ps(dst.as_mut_ptr().add(i + 8), d1);
        }
        i += 16;
    }
    while i < n {
        // SAFETY: i < n
        unsafe { *dst.get_unchecked_mut(i) += weight * *src.get_unchecked(i) };
        i += 1;
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn axpy_f32_neon(dst: &mut [f32], src: &[f32], weight: f32) {
    use std::arch::aarch64::{vdupq_n_f32, vfmaq_f32, vld1q_f32, vst1q_f32};
    let n = dst.len();
    let vw = vdupq_n_f32(weight);
    let mut i = 0;
    while i + 8 <= n {
        // SAFETY: i + 8 <= n == dst.len() == src.len()
        unsafe {
            let d0 = vfmaq_f32(
                vld1q_f32(dst.as_ptr().add(i)),
                vld1q_f32(src.as_ptr().add(i)),
                vw,
            );
            let d1 = vfmaq_f32(
                vld1q_f32(dst.as_ptr().add(i + 4)),
                vld1q_f32(src.as_ptr().add(i + 4)),
                vw,
            );
            vst1q_f32(dst.as_mut_ptr().add(i), d0);
            vst1q_f32(dst.as_mut_ptr().add(i + 4), d1);
        }
        i += 8;
    }
    while i < n {
        // SAFETY: i < n
        unsafe { *dst.get_unchecked_mut(i) += weight * *src.get_unchecked(i) };
        i += 1;
    }
}

/// 增量 Prefill 因果自注意力：
/// - `prefix_k/v` 按固定步幅 `[h, max_prefix, d]` 存放，`0..lcp` 保留历史缓存；
/// - 仅将 `new_t` 个新增 token 写入 `lcp..lcp+new_t`，并在 `new_t >= 4` 时跨头并行计算注意力。
#[allow(clippy::too_many_arguments)]
fn prefill_attention_incremental(
    qkv: &[f32],
    lcp: usize,
    new_t: usize,
    max_prefix: usize,
    h: usize,
    d: usize,
    scale: f32,
    prefix_k: &mut [f32],
    prefix_v: &mut [f32],
    out: &mut [f32],
) {
    let c = h * d;
    let stride = 3 * c;
    let head_stride = max_prefix * d;

    // 写入新增段 K/V 到 [h, lcp..lcp+new_t, d]
    for ti in 0..new_t {
        let base = ti * stride;
        let pos = lcp + ti;
        for hi in 0..h {
            let dst_off = hi * head_stride + pos * d;
            let k_src = base + c + hi * d;
            let v_src = base + 2 * c + hi * d;
            prefix_k[dst_off..dst_off + d].copy_from_slice(&qkv[k_src..k_src + d]);
            prefix_v[dst_off..dst_off + d].copy_from_slice(&qkv[v_src..v_src + d]);
        }
    }

    let total_t = lcp + new_t;
    if new_t >= 8 {
        // 多头并行计算每个头的 [new_t, d] 输出再回填到 [new_t, c]
        let head_outs: Vec<Vec<f32>> = (0..h)
            .into_par_iter()
            .map(|hi| {
                let k_head = &prefix_k[hi * head_stride..(hi + 1) * head_stride];
                let v_head = &prefix_v[hi * head_stride..(hi + 1) * head_stride];
                let mut scores = vec![0.0f32; total_t];
                let mut h_out = vec![0.0f32; new_t * d];
                for qi in 0..new_t {
                    let pos = lcp + qi;
                    let q = &qkv[qi * stride + hi * d..qi * stride + (hi + 1) * d];
                    let mut max_s = f32::NEG_INFINITY;
                    for kj in 0..=pos {
                        let s = dot_f32(q, &k_head[kj * d..(kj + 1) * d]) * scale;
                        scores[kj] = s;
                        if s > max_s {
                            max_s = s;
                        }
                    }
                    let mut sum = 0.0f32;
                    for s in &mut scores[..=pos] {
                        let e = (*s - max_s).exp();
                        *s = e;
                        sum += e;
                    }
                    let inv_sum = 1.0 / sum;
                    let dst = &mut h_out[qi * d..(qi + 1) * d];
                    for (kj, &w) in scores[..=pos].iter().enumerate() {
                        axpy_f32(dst, &v_head[kj * d..(kj + 1) * d], w * inv_sum);
                    }
                }
                h_out
            })
            .collect();
        for (hi, h_out) in head_outs.iter().enumerate() {
            for qi in 0..new_t {
                out[qi * c + hi * d..qi * c + (hi + 1) * d]
                    .copy_from_slice(&h_out[qi * d..(qi + 1) * d]);
            }
        }
        return;
    }

    let mut stack_scores = [0.0f32; 256];
    let mut heap_scores = Vec::new();
    let scores: &mut [f32] = if total_t <= stack_scores.len() {
        &mut stack_scores[..total_t]
    } else {
        heap_scores.resize(total_t, 0.0);
        &mut heap_scores[..total_t]
    };

    for hi in 0..h {
        let k_head = &prefix_k[hi * head_stride..(hi + 1) * head_stride];
        let v_head = &prefix_v[hi * head_stride..(hi + 1) * head_stride];
        for qi in 0..new_t {
            let pos = lcp + qi;
            let q = &qkv[qi * stride + hi * d..qi * stride + (hi + 1) * d];
            let mut max_s = f32::NEG_INFINITY;
            for kj in 0..=pos {
                let s = dot_f32(q, &k_head[kj * d..(kj + 1) * d]) * scale;
                scores[kj] = s;
                if s > max_s {
                    max_s = s;
                }
            }
            let mut sum = 0.0f32;
            for s in &mut scores[..=pos] {
                let e = (*s - max_s).exp();
                *s = e;
                sum += e;
            }
            let inv_sum = 1.0 / sum;
            let dst = &mut out[qi * c + hi * d..qi * c + (hi + 1) * d];
            dst.fill(0.0);
            for (kj, &w) in scores[..=pos].iter().enumerate() {
                axpy_f32(dst, &v_head[kj * d..(kj + 1) * d], w * inv_sum);
            }
        }
    }
}

/// 单步解码多头注意力：固定步幅只读前缀 `prefix_k/v` + 本束 `dec_k/v[0..=step_idx]`。
#[allow(clippy::too_many_arguments)]
fn decode_attention(
    qkv: &[f32],
    width: usize,
    h: usize,
    d: usize,
    max_prefix: usize,
    pre_len: usize,
    step_idx: usize,
    max_steps: usize,
    scale: f32,
    prefix_k: &[f32],
    prefix_v: &[f32],
    dec_k: &mut [f32],
    dec_v: &mut [f32],
    out: &mut [f32],
) {
    let c = h * d;
    let stride = 3 * c;
    let total_len = pre_len + step_idx + 1;
    let pre_head_stride = max_prefix * d;
    let dec_head_stride = max_steps * d;
    let beam_stride = h * dec_head_stride;

    let mut stack_scores = [0.0f32; 256];
    let mut heap_scores = Vec::new();
    let scores: &mut [f32] = if total_len <= stack_scores.len() {
        &mut stack_scores[..total_len]
    } else {
        heap_scores.resize(total_len, 0.0);
        &mut heap_scores[..total_len]
    };

    for bi in 0..width {
        let base = bi * stride;
        for hi in 0..h {
            let q = &qkv[base + hi * d..base + (hi + 1) * d];
            let k_new = &qkv[base + c + hi * d..base + c + (hi + 1) * d];
            let v_new = &qkv[base + 2 * c + hi * d..base + 2 * c + (hi + 1) * d];

            let dec_head_off = bi * beam_stride + hi * dec_head_stride;
            let new_off = dec_head_off + step_idx * d;
            dec_k[new_off..new_off + d].copy_from_slice(k_new);
            dec_v[new_off..new_off + d].copy_from_slice(v_new);

            let pre_k_head = &prefix_k[hi * pre_head_stride..hi * pre_head_stride + pre_len * d];
            let pre_v_head = &prefix_v[hi * pre_head_stride..hi * pre_head_stride + pre_len * d];
            let dec_k_head = &dec_k[dec_head_off..dec_head_off + (step_idx + 1) * d];
            let dec_v_head = &dec_v[dec_head_off..dec_head_off + (step_idx + 1) * d];

            let mut max_s = f32::NEG_INFINITY;
            for j in 0..pre_len {
                let s = dot_f32(q, &pre_k_head[j * d..(j + 1) * d]) * scale;
                scores[j] = s;
                if s > max_s {
                    max_s = s;
                }
            }
            for j in 0..=step_idx {
                let s = dot_f32(q, &dec_k_head[j * d..(j + 1) * d]) * scale;
                scores[pre_len + j] = s;
                if s > max_s {
                    max_s = s;
                }
            }
            let mut sum = 0.0f32;
            for s in scores.iter_mut() {
                let e = (*s - max_s).exp();
                *s = e;
                sum += e;
            }
            let inv_sum = 1.0 / sum;
            let dst = &mut out[bi * c + hi * d..bi * c + (hi + 1) * d];
            dst.fill(0.0);
            for j in 0..pre_len {
                axpy_f32(dst, &pre_v_head[j * d..(j + 1) * d], scores[j] * inv_sum);
            }
            for j in 0..=step_idx {
                axpy_f32(
                    dst,
                    &dec_v_head[j * d..(j + 1) * d],
                    scores[pre_len + j] * inv_sum,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{add_inplace, axpy_f32, dot_f32, gelu_erf_chunk, layer_norm_rows};

    #[test]
    fn simd_kernels_match_scalar_reference() {
        let mut vals: Vec<f32> = (-200..=200).map(|i| i as f32 * 0.05).collect();
        let expected_gelu: Vec<f32> = vals
            .iter()
            .map(|&x| {
                let z = (x * std::f32::consts::FRAC_1_SQRT_2).abs();
                let t = 1.0 / (1.0 + 0.327_591_1 * z);
                let poly = t
                    * (0.254_829_6
                        + t * (-0.284_496_72
                            + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
                let erf_abs = 1.0 - poly * (-z * z).exp();
                let erf = if x < 0.0 { -erf_abs } else { erf_abs };
                0.5 * x * (1.0 + erf)
            })
            .collect();
        gelu_erf_chunk(&mut vals);
        for (i, (&got, &exp)) in vals.iter().zip(&expected_gelu).enumerate() {
            assert!(
                (got - exp).abs() < 1e-5,
                "gelu mismatch at {i}: got {got} vs exp {exp}"
            );
        }

        let a: Vec<f32> = (0..71).map(|i| (i as f32 - 35.0) * 0.13).collect();
        let b: Vec<f32> = (0..71).map(|i| (i as f32 - 20.0) * 0.07).collect();
        let ref_dot: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
        assert!((dot_f32(&a, &b) - ref_dot).abs() < 1e-4);

        let mut dst = a.clone();
        axpy_f32(&mut dst, &b, 0.35);
        for (i, ((&d, &oa), &ob)) in dst.iter().zip(&a).zip(&b).enumerate() {
            assert!((d - (oa + 0.35 * ob)).abs() < 1e-5, "axpy mismatch at {i}");
        }

        let mut sum_dst = a.clone();
        add_inplace(&mut sum_dst, &b);
        for (i, ((&d, &oa), &ob)) in sum_dst.iter().zip(&a).zip(&b).enumerate() {
            assert!((d - (oa + ob)).abs() < 1e-5, "add mismatch at {i}");
        }

        let c = 67;
        let x: Vec<f32> = (0..2 * c)
            .map(|i| ((i * 17 % 53) as f32 - 26.0) * 0.2)
            .collect();
        let gamma: Vec<f32> = (0..c).map(|i| 0.8 + i as f32 * 0.01).collect();
        let beta: Vec<f32> = (0..c).map(|i| -0.1 + i as f32 * 0.005).collect();
        let mut out = vec![0.0f32; 2 * c];
        layer_norm_rows(&x, 2, c, &gamma, &beta, &mut out);
        for row in 0..2 {
            let src = &x[row * c..(row + 1) * c];
            let mean: f32 = src.iter().sum::<f32>() / c as f32;
            let var: f32 = src.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / c as f32;
            let inv_std = 1.0 / (var + 1e-5).sqrt();
            for i in 0..c {
                let want = (src[i] - mean) * inv_std * gamma[i] + beta[i];
                assert!(
                    (out[row * c + i] - want).abs() < 1e-5,
                    "ln mismatch at {row},{i}"
                );
            }
        }
    }
}
