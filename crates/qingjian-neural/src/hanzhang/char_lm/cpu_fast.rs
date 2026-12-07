//! CPU Q8 零分配快路径：针对 `CharLm` 的 P2C 束搜索做共享只读前缀 + 逐束增量 KV 缓存与全切片前向。
//!
//! 相比经由 `candle::Tensor` 逐算子调度：
//! - 前缀（左文 + 拼音 + `<sep>`，约 90 token）的 K/V 只算一份并保持只读，束搜索重排不再拷贝前缀；
//! - 解码每步的 K/V 写进预分配连续缓冲，无 `Tensor::cat`、`transpose().contiguous()` 或临时分配；
//! - 激活量化缓冲、层归一化、GELU、注意力与 logits 全程复用同一份 `Workspace` 切片；
//! - 整个束搜索只进一次推理线程池。

use std::sync::{Arc, Mutex};

use rayon::prelude::{ParallelIterator, ParallelSliceMut};

use super::q8_matrix::Q8Matrix;
use crate::hanzhang::config::ModelConfig;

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
        scratch: &mut Vec<f32>,
        out: &mut [f32],
    ) {
        self.matrix
            .matmul_into_with_scratch(x, m, self.bias.as_deref(), xq, xs, scratch, out);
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

/// 跨查询复用的缓存包（避免每次查询反复分配/清零数 MB 引发缺页开销）。
pub(super) struct FastBuffers {
    kv: SplitKvCache,
    ws: Workspace,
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

/// 拆分式 KV 缓存：前缀只读共享，解码段按 `(beam, head, step, head_dim)` 预分配连续布局。
struct SplitKvCache {
    n_layer: usize,
    n_head: usize,
    head_dim: usize,
    prefix_len: usize,
    max_beam: usize,
    max_steps: usize,
    /// 每层 `[n_head * prefix_len * head_dim]`
    prefix_k: Vec<Vec<f32>>,
    prefix_v: Vec<Vec<f32>>,
    /// 每层 `[max_beam * n_head * max_steps * head_dim]`
    dec_k: Vec<Vec<f32>>,
    dec_v: Vec<Vec<f32>>,
    /// 重排束时复用的临时缓冲（避免每步分配）
    scratch_k: Vec<f32>,
    scratch_v: Vec<f32>,
}

impl SplitKvCache {
    fn ensure_capacity(
        &mut self,
        n_layer: usize,
        n_head: usize,
        head_dim: usize,
        prefix_len: usize,
        max_beam: usize,
        max_steps: usize,
    ) {
        self.n_layer = n_layer;
        self.n_head = n_head;
        self.head_dim = head_dim;
        self.prefix_len = prefix_len;
        self.max_beam = max_beam;
        self.max_steps = max_steps;
        let pre_size = n_head * prefix_len * head_dim;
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
    }

    fn new(
        n_layer: usize,
        n_head: usize,
        head_dim: usize,
        prefix_len: usize,
        max_beam: usize,
        max_steps: usize,
    ) -> Self {
        let mut s = Self {
            n_layer: 0,
            n_head: 0,
            head_dim: 0,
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
        s.ensure_capacity(n_layer, n_head, head_dim, prefix_len, max_beam, max_steps);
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
    matmul_scratch: Vec<f32>,
}

impl Workspace {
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
            matmul_scratch: Vec::with_capacity(max_m * 4 * c),
        };
        ws.ensure_capacity(max_m, c, vocab);
        ws
    }
}

/// 纯切片前向会话：持有拆分式 KV 缓存与工作区，Drop 时自动归还缓冲池实现零跨次分配。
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
    /// 跑完整个前缀 `prefix`（含 `<sep>`），写入只读前缀 KV 缓存，并返回最后一位的 log-softmax（长度 `vocab`）。
    pub(super) fn prefill(
        weights: &'a CpuFastWeights,
        prefix: &[u32],
        max_beam: usize,
        max_steps: usize,
    ) -> (Self, Vec<f32>) {
        let cfg = &weights.cfg;
        let c = cfg.n_embd;
        let h = cfg.n_head;
        let d = c / h;
        let t = prefix.len();
        let vocab = cfg.vocab_size;

        let mut buf = weights
            .buffers
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .unwrap_or_else(|| FastBuffers {
                kv: SplitKvCache::new(cfg.n_layer, h, d, t, max_beam, max_steps.max(1)),
                ws: Workspace::new(t.max(max_beam), c, vocab),
            });
        buf.kv
            .ensure_capacity(cfg.n_layer, h, d, t, max_beam, max_steps.max(1));
        buf.ws.ensure_capacity(t.max(max_beam), c, vocab);

        let kv = &mut buf.kv;
        let ws = &mut buf.ws;

        // 1. Token embedding + Positional embedding
        for (i, &tok) in prefix.iter().enumerate() {
            let dst = &mut ws.x[i * c..(i + 1) * c];
            if (tok as usize) < weights.tok_emb.rows() {
                weights.tok_emb.row_into(tok as usize, dst);
            } else {
                dst.fill(0.0);
            }
            let pos = &weights.pos_emb[i * c..(i + 1) * c];
            for (v, &p) in dst.iter_mut().zip(pos) {
                *v += p;
            }
        }

        // 2. Transformer blocks
        let scale = 1.0 / (d as f32).sqrt();
        for (layer, block) in weights.blocks.iter().enumerate() {
            layer_norm_rows(
                &ws.x[..t * c],
                t,
                c,
                &block.ln1.gamma,
                &block.ln1.beta,
                &mut ws.norm[..t * c],
            );
            block.qkv.forward_into(
                &ws.norm[..t * c],
                t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.matmul_scratch,
                &mut ws.qkv[..t * 3 * c],
            );

            // 写入只读前缀 K / V（[h, t, d] 布局）并执行因果自注意力
            prefill_attention(
                &ws.qkv[..t * 3 * c],
                t,
                h,
                d,
                scale,
                &mut kv.prefix_k[layer],
                &mut kv.prefix_v[layer],
                &mut ws.attn_out[..t * c],
            );

            block.attn_proj.forward_into(
                &ws.attn_out[..t * c],
                t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.matmul_scratch,
                &mut ws.proj[..t * c],
            );
            add_inplace(&mut ws.x[..t * c], &ws.proj[..t * c]);

            layer_norm_rows(
                &ws.x[..t * c],
                t,
                c,
                &block.ln2.gamma,
                &block.ln2.beta,
                &mut ws.norm[..t * c],
            );
            block.fc.forward_into(
                &ws.norm[..t * c],
                t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.matmul_scratch,
                &mut ws.fc[..t * 4 * c],
            );
            gelu_erf_inplace(&mut ws.fc[..t * 4 * c]);
            block.mlp_proj.forward_into(
                &ws.fc[..t * 4 * c],
                t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.matmul_scratch,
                &mut ws.proj[..t * c],
            );
            add_inplace(&mut ws.x[..t * c], &ws.proj[..t * c]);
        }

        // 3. 只对最后 1 个 token 做 ln_f + head + log_softmax
        let last_in = &ws.x[(t - 1) * c..t * c];
        layer_norm_rows(
            last_in,
            1,
            c,
            &weights.ln_f.gamma,
            &weights.ln_f.beta,
            &mut ws.norm[..c],
        );
        let mut log_probs = vec![0.0f32; vocab];
        weights.head.matmul_into_with_scratch(
            &ws.norm[..c],
            1,
            None,
            &mut ws.xq,
            &mut ws.xs,
            &mut ws.matmul_scratch,
            &mut log_probs,
        );
        log_softmax_inplace(&mut log_probs);

        let session = Self {
            weights,
            buffers: Some(buf),
            dec_steps: 0,
        };
        (session, log_probs)
    }

    /// 按 `order` 重排解码段 KV，并向前推进一步 `tokens`（长度 = `width <= max_beam`），
    /// 返回 `[width * vocab]` 行优先 log-softmax（复用内部缓冲）。
    pub fn step(&mut self, order: &[u32], tokens: &[u32]) -> &[f32] {
        let width = tokens.len();
        let buf = self.buffers.as_mut().expect("buffers present");
        let kv = &mut buf.kv;
        let ws = &mut buf.ws;
        debug_assert_eq!(order.len(), width);
        debug_assert!(width <= kv.max_beam);
        debug_assert!(self.dec_steps < kv.max_steps);

        // 重排已生成的解码 KV（仅拷贝 dec_steps 步，不动只读前缀）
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
                &mut ws.matmul_scratch,
                &mut ws.qkv[..width * 3 * c],
            );

            decode_attention(
                &ws.qkv[..width * 3 * c],
                width,
                h,
                d,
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
                &mut ws.matmul_scratch,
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
                &mut ws.matmul_scratch,
                &mut ws.fc[..width * 4 * c],
            );
            gelu_erf_inplace(&mut ws.fc[..width * 4 * c]);
            block.mlp_proj.forward_into(
                &ws.fc[..width * 4 * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.matmul_scratch,
                &mut ws.proj[..width * c],
            );
            add_inplace(&mut ws.x[..width * c], &ws.proj[..width * c]);
        }

        self.dec_steps += 1;

        // 3. ln_f + head + log_softmax
        layer_norm_rows(
            &ws.x[..width * c],
            width,
            c,
            &self.weights.ln_f.gamma,
            &self.weights.ln_f.beta,
            &mut ws.norm[..width * c],
        );
        if ws.logits.len() < width * vocab {
            ws.logits.resize(width * vocab, 0.0);
        }
        let logits = &mut ws.logits[..width * vocab];
        self.weights.head.matmul_into_with_scratch(
            &ws.norm[..width * c],
            width,
            None,
            &mut ws.xq,
            &mut ws.xs,
            &mut ws.matmul_scratch,
            logits,
        );
        logits.par_chunks_mut(vocab).for_each(log_softmax_inplace);
        logits
    }
}

#[inline]
fn add_inplace(dst: &mut [f32], src: &[f32]) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d += s;
    }
}

fn layer_norm_rows(x: &[f32], m: usize, c: usize, gamma: &[f32], beta: &[f32], out: &mut [f32]) {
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

#[inline]
fn gelu_erf_chunk(values: &mut [f32]) {
    const INV_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
    for v in values.iter_mut() {
        let x = *v;
        let z = (x * INV_SQRT_2).abs();
        let t = 1.0 / (1.0 + 0.3275911 * z);
        let poly = t
            * (0.254_829_6
                + t * (-0.284_496_72 + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
        let erf_abs = 1.0 - poly * (-z * z).exp();
        let erf = if x < 0.0 { -erf_abs } else { erf_abs };
        *v = 0.5 * x * (1.0 + erf);
    }
}

/// 精确 `gelu_erf(x) = 0.5 * x * (1 + erf(x / sqrt(2)))`，大数据量（prefill）时自动并行。
fn gelu_erf_inplace(values: &mut [f32]) {
    if values.len() >= 16384 {
        values.par_chunks_mut(4096).for_each(gelu_erf_chunk);
    } else {
        gelu_erf_chunk(values);
    }
}

fn log_softmax_inplace(row: &mut [f32]) {
    let mut max_v = f32::NEG_INFINITY;
    for &v in row.iter() {
        if v > max_v {
            max_v = v;
        }
    }
    let mut sum = 0.0f32;
    for &v in row.iter() {
        sum += (v - max_v).exp();
    }
    let lse = max_v + sum.ln();
    for v in row.iter_mut() {
        *v -= lse;
    }
}

#[inline]
fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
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

#[inline]
fn axpy_f32(dst: &mut [f32], src: &[f32], weight: f32) {
    for (d, &s) in dst.iter_mut().zip(src) {
        *d += weight * s;
    }
}

/// Prefill 因果自注意力：把 `qkv`（`[t, 3*c]`）的 K / V 写入 `[h, t, d]` 前缀缓存，并算出 `[t, c]` 注意力输出。
#[allow(clippy::too_many_arguments)]
fn prefill_attention(
    qkv: &[f32],
    t: usize,
    h: usize,
    d: usize,
    scale: f32,
    prefix_k: &mut [f32],
    prefix_v: &mut [f32],
    out: &mut [f32],
) {
    let c = h * d;
    let stride = 3 * c;
    // 拷贝 K/V 到 [h, t, d] 连续布局
    for ti in 0..t {
        let base = ti * stride;
        for hi in 0..h {
            let dst_off = (hi * t + ti) * d;
            let k_src = base + c + hi * d;
            let v_src = base + 2 * c + hi * d;
            prefix_k[dst_off..dst_off + d].copy_from_slice(&qkv[k_src..k_src + d]);
            prefix_v[dst_off..dst_off + d].copy_from_slice(&qkv[v_src..v_src + d]);
        }
    }

    let mut scores = vec![0.0f32; t];
    for hi in 0..h {
        let k_head = &prefix_k[hi * t * d..(hi + 1) * t * d];
        let v_head = &prefix_v[hi * t * d..(hi + 1) * t * d];
        for qi in 0..t {
            let q = &qkv[qi * stride + hi * d..qi * stride + (hi + 1) * d];
            let mut max_s = f32::NEG_INFINITY;
            for kj in 0..=qi {
                let s = dot_f32(q, &k_head[kj * d..(kj + 1) * d]) * scale;
                scores[kj] = s;
                if s > max_s {
                    max_s = s;
                }
            }
            let mut sum = 0.0f32;
            for s in &mut scores[..=qi] {
                let e = (*s - max_s).exp();
                *s = e;
                sum += e;
            }
            let inv_sum = 1.0 / sum;
            let dst = &mut out[qi * c + hi * d..qi * c + (hi + 1) * d];
            dst.fill(0.0);
            for (kj, &w) in scores[..=qi].iter().enumerate() {
                axpy_f32(dst, &v_head[kj * d..(kj + 1) * d], w * inv_sum);
            }
        }
    }
}

/// 单步解码多头注意力：对每个 `(beam, head)` 将新 K/V 写入 `dec_k/dec_v[step_idx]`，
/// 再直接对共享前缀 `prefix_k/v` 与本束 `dec_k/v[0..=step_idx]` 做无拷贝注意力。
#[allow(clippy::too_many_arguments)]
fn decode_attention(
    qkv: &[f32],
    width: usize,
    h: usize,
    d: usize,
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
    let head_stride = max_steps * d;
    let beam_stride = h * head_stride;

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

            let dec_head_off = bi * beam_stride + hi * head_stride;
            let new_off = dec_head_off + step_idx * d;
            dec_k[new_off..new_off + d].copy_from_slice(k_new);
            dec_v[new_off..new_off + d].copy_from_slice(v_new);

            let pre_k_head = &prefix_k[hi * pre_len * d..(hi + 1) * pre_len * d];
            let pre_v_head = &prefix_v[hi * pre_len * d..(hi + 1) * pre_len * d];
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
