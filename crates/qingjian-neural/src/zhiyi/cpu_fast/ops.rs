//! 知意 CPU SIMD 快路径的基础算子与零拷贝 mmap 权重工具。

use std::collections::HashMap;

use candle_core::DType;
use candle_core::safetensors::MmapedSafetensors;
use rayon::prelude::{
    IndexedParallelIterator, IntoParallelIterator, ParallelIterator, ParallelSliceMut,
};

use super::q8_row::{Q8RowMatrix, QuantScratch};
use crate::NeuralError;
use crate::hanzhang::{axpy_f32, dot_f32, gelu_erf_inplace};

/// 仅用于多线程写入互不重叠输出片段的原始指针包装。
#[derive(Clone, Copy)]
struct SendMutPtr(*mut f32);

// SAFETY: 调用方保证每个并行任务仅写入各自专属且互不重叠的切片区间。
unsafe impl Send for SendMutPtr {}
unsafe impl Sync for SendMutPtr {}

impl SendMutPtr {
    #[inline]
    unsafe fn slice_mut<'a>(self, offset: usize, len: usize) -> &'a mut [f32] {
        // SAFETY: 由调用方保证范围不越界且不与其他线程重叠。
        unsafe { std::slice::from_raw_parts_mut(self.0.add(offset), len) }
    }
}

/// IEEE 754 binary16 → f32（小端 u16）。
#[inline]
pub(super) fn f16_to_f32(h: u16) -> f32 {
    let s = ((h >> 15) as u32) << 31;
    let e = ((h >> 10) & 0x1f) as u32;
    let m = (h & 0x3ff) as u32;
    if e == 0 {
        let v = m as f32 * 2f32.powi(-24);
        if s != 0 { -v } else { v }
    } else if e == 31 {
        f32::from_bits(s | 0x7f80_0000 | (m << 13))
    } else {
        f32::from_bits(s | ((e + 112) << 23) | (m << 13))
    }
}

/// 从小端 F16 字节切片解包一行到 `out`。
#[inline]
pub(super) fn unpack_f16_row(bytes: &[u8], out: &mut [f32]) {
    for (dst, &pair) in out.iter_mut().zip(bytes.as_chunks::<2>().0) {
        *dst = f16_to_f32(u16::from_le_bytes(pair));
    }
}

/// 从小端 F32 字节切片解包一行到 `out`。
#[inline]
pub(super) fn unpack_f32_row(bytes: &[u8], out: &mut [f32]) {
    for (dst, &quad) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *dst = f32::from_le_bytes(quad);
    }
}

/// 从 ggml Q4_0 字节切片解包一行到 `out`（每 32 个元素 18 字节：2B f16 缩放 + 16B 低/高半字节）。
#[inline]
pub(super) fn unpack_q4_0_row(bytes: &[u8], out: &mut [f32]) {
    debug_assert_eq!(out.len() % 32, 0);
    for (dst_block, block) in out
        .as_chunks_mut::<32>()
        .0
        .iter_mut()
        .zip(bytes.as_chunks::<18>().0)
    {
        let d = f16_to_f32(u16::from_le_bytes([block[0], block[1]]));
        let qs = &block[2..18];
        for i in 0..16 {
            let b = qs[i];
            dst_block[i] = ((b & 0x0f) as f32 - 8.0) * d;
            dst_block[i + 16] = ((b >> 4) as f32 - 8.0) * d;
        }
    }
}

/// mmap 嵌入表的存储格式（零拷贝，按需只解压查到的行）。
#[derive(Clone, Copy)]
pub(super) enum MmapFormat {
    F16,
    F32,
    Q4_0,
}

/// 指向 `MmapedSafetensors` 里某张大表的零拷贝描述符（不把整张表拷进堆内存）。
pub(super) struct MmapTable {
    name: String,
    pub rows: usize,
    pub cols: usize,
    format: MmapFormat,
}

/// 一次查表前提前取出的字节视图，避免循环内反复查 `MmapedSafetensors` 哈希表。
pub(super) struct MmapView<'a> {
    data: &'a [u8],
    rows: usize,
    cols: usize,
    format: MmapFormat,
}

impl MmapView<'_> {
    #[inline]
    pub fn row_into(&self, row: usize, out: &mut [f32]) {
        debug_assert_eq!(out.len(), self.cols);
        let row = row.min(self.rows.saturating_sub(1));
        match self.format {
            MmapFormat::F16 => {
                let stride = self.cols * 2;
                unpack_f16_row(&self.data[row * stride..(row + 1) * stride], out);
            }
            MmapFormat::F32 => {
                let stride = self.cols * 4;
                unpack_f32_row(&self.data[row * stride..(row + 1) * stride], out);
            }
            MmapFormat::Q4_0 => {
                let stride = self.cols / 32 * 18;
                unpack_q4_0_row(&self.data[row * stride..(row + 1) * stride], out);
            }
        }
    }

    #[inline]
    pub fn dot_row(&self, row: usize, q: &[f32], scratch: &mut [f32]) -> f32 {
        self.row_into(row, scratch);
        dot_f32(q, scratch)
    }
}

impl MmapTable {
    pub fn open(
        st: &MmapedSafetensors,
        name: &str,
        q4_0: &HashMap<String, Vec<usize>>,
    ) -> Result<Self, NeuralError> {
        let view = st.get(name)?;
        if let Some(dims) = q4_0.get(name) {
            if dims.len() != 2 || !dims[1].is_multiple_of(32) {
                return Err(NeuralError::Corrupt("invalid q4_0 table shape"));
            }
            let row_bytes = dims[1] / 32 * 18;
            if view.data().len() != dims[0] * row_bytes {
                return Err(NeuralError::Corrupt("q4_0 table byte length mismatch"));
            }
            return Ok(Self {
                name: name.to_owned(),
                rows: dims[0],
                cols: dims[1],
                format: MmapFormat::Q4_0,
            });
        }
        let shape = view.shape();
        if shape.len() != 2 {
            return Err(NeuralError::Corrupt("expected 2-D embedding table"));
        }
        let format = match DType::try_from(view.dtype())? {
            DType::F16 => MmapFormat::F16,
            DType::F32 => MmapFormat::F32,
            _ => return Err(NeuralError::Corrupt("unsupported embedding table dtype")),
        };
        Ok(Self {
            name: name.to_owned(),
            rows: shape[0],
            cols: shape[1],
            format,
        })
    }

    #[inline]
    pub fn view<'a>(&self, st: &'a MmapedSafetensors) -> Result<MmapView<'a>, NeuralError> {
        let view = st.get(&self.name)?;
        Ok(MmapView {
            data: view.data(),
            rows: self.rows,
            cols: self.cols,
            format: self.format,
        })
    }
}

/// 从 `MmapedSafetensors` 读出小型一维/二维 F16 或 F32 向量为 `Vec<f32>`。
pub(super) fn read_f32_vec(st: &MmapedSafetensors, name: &str) -> Result<Vec<f32>, NeuralError> {
    let view = st.get(name)?;
    let n: usize = view.shape().iter().product();
    let mut out = vec![0f32; n];
    match DType::try_from(view.dtype())? {
        DType::F16 => unpack_f16_row(view.data(), &mut out),
        DType::F32 => unpack_f32_row(view.data(), &mut out),
        _ => return Err(NeuralError::Corrupt("unsupported float tensor dtype")),
    }
    Ok(out)
}

/// 从 `MmapedSafetensors` 读出 `I32` 整数表为 `Vec<i32>`。
pub(super) fn read_i32_vec(st: &MmapedSafetensors, name: &str) -> Result<Vec<i32>, NeuralError> {
    let view = st.get(name)?;
    let data = view.data();
    let n: usize = view.shape().iter().product();
    if data.len() != n * 4 {
        return Err(NeuralError::Corrupt("unexpected i32 tensor byte length"));
    }
    let mut out = Vec::with_capacity(n);
    for &quad in data.as_chunks::<4>().0 {
        out.push(i32::from_le_bytes(quad));
    }
    Ok(out)
}

/// 把一行原始权重展开成 `f32`。
type UnpackRow = fn(&[u8], &mut [f32]);

/// 按行对称 int8 线性层（`i8mm` / `dotprod` / `avx512vnni` / `avx2`）+ 可选偏置。
pub(super) struct QLinearCpu {
    pub weight: Q8RowMatrix,
    pub bias: Option<Vec<f32>>,
}

impl QLinearCpu {
    pub fn load(
        st: &MmapedSafetensors,
        weight_name: &str,
        bias_name: Option<&str>,
        q4_0: &HashMap<String, Vec<usize>>,
    ) -> Result<Self, NeuralError> {
        Self::load_selected(st, weight_name, bias_name, q4_0, None)
    }

    /// 只载入 `rows` 这些行（权重与偏置一起），按给的顺序排。
    pub fn load_rows(
        st: &MmapedSafetensors,
        weight_name: &str,
        bias_name: Option<&str>,
        q4_0: &HashMap<String, Vec<usize>>,
        rows: &[usize],
    ) -> Result<Self, NeuralError> {
        Self::load_selected(st, weight_name, bias_name, q4_0, Some(rows))
    }

    fn load_selected(
        st: &MmapedSafetensors,
        weight_name: &str,
        bias_name: Option<&str>,
        q4_0: &HashMap<String, Vec<usize>>,
        selected: Option<&[usize]>,
    ) -> Result<Self, NeuralError> {
        let view = st.get(weight_name)?;
        let data = view.data();
        let packed = q4_0.get(weight_name);
        let shape = packed.map_or(view.shape(), Vec::as_slice);
        let &[total, cols] = shape else {
            return Err(NeuralError::Corrupt("expected 2-D linear weight"));
        };
        if selected.is_some_and(|rows| rows.iter().any(|&r| r >= total)) {
            return Err(NeuralError::Corrupt("linear row out of range"));
        }
        let count = selected.map_or(total, <[usize]>::len);
        let source = |r: usize| selected.map_or(r, |rows| rows[r]);
        let (stride, unpack): (usize, UnpackRow) = if packed.is_some() {
            (cols / 32 * 18, unpack_q4_0_row)
        } else {
            match DType::try_from(view.dtype())? {
                DType::F16 => (cols * 2, unpack_f16_row),
                DType::F32 => (cols * 4, unpack_f32_row),
                _ => return Err(NeuralError::Corrupt("unsupported linear weight dtype")),
            }
        };
        let weight = Q8RowMatrix::quantize_from_rows(count, cols, |r, buf| {
            let at = source(r) * stride;
            unpack(&data[at..at + stride], buf);
        })
        .ok_or(NeuralError::Corrupt(
            "linear weight cols not multiple of 32",
        ))?;

        let bias = bias_name.map(|b| read_f32_vec(st, b)).transpose()?;
        let bias = match (bias, selected) {
            (Some(all), Some(rows)) => Some(
                rows.iter()
                    .map(|&r| all.get(r).copied())
                    .collect::<Option<Vec<f32>>>()
                    .ok_or(NeuralError::Corrupt("linear bias row out of range"))?,
            ),
            (bias, _) => bias,
        };
        Ok(Self { weight, bias })
    }

    #[inline]
    pub fn matmul_into(&self, x: &[f32], m: usize, scratch: &mut QuantScratch, out: &mut [f32]) {
        self.weight
            .matmul_into(x, m, self.bias.as_deref(), scratch, out);
    }
}

/// 逐行 LayerNorm（最后一维，`bias` 可选）。
pub(super) fn layer_norm_rows(
    x: &[f32],
    t: usize,
    d: usize,
    weight: &[f32],
    bias: Option<&[f32]>,
    eps: f32,
    out: &mut [f32],
) {
    let inv_d = 1.0 / d as f32;
    for row in 0..t {
        let src = &x[row * d..(row + 1) * d];
        let dst = &mut out[row * d..(row + 1) * d];
        let mut sum = 0.0f32;
        for &v in src {
            sum += v;
        }
        let mean = sum * inv_d;
        let mut var_sum = 0.0f32;
        for &v in src {
            let c = v - mean;
            var_sum += c * c;
        }
        let inv_std = 1.0 / (var_sum * inv_d + eps).sqrt();
        match bias {
            Some(b) => {
                for i in 0..d {
                    dst[i] = (src[i] - mean) * inv_std * weight[i] + b[i];
                }
            }
            None => {
                for i in 0..d {
                    dst[i] = (src[i] - mean) * inv_std * weight[i];
                }
            }
        }
    }
}

/// 预计算 RoPE 的 `(cos, sin)` 表，形状 `[max_len, head_dim]`（rotate-half 布局：前后两半相同频率）。
pub(super) fn build_rope_table(max_len: usize, head_dim: usize, base: f64) -> (Vec<f32>, Vec<f32>) {
    let half = head_dim / 2;
    let freqs: Vec<f64> = (0..half)
        .map(|i| 1.0 / base.powf((2 * i) as f64 / head_dim as f64))
        .collect();
    let mut cos = Vec::with_capacity(max_len * head_dim);
    let mut sin = Vec::with_capacity(max_len * head_dim);
    for pos in 0..max_len {
        let p = pos as f64;
        for &f in &freqs {
            let a = (p * f) as f32;
            cos.push(a.cos());
            sin.push(a.sin());
        }
        for &f in &freqs {
            let a = (p * f) as f32;
            cos.push(a.cos());
            sin.push(a.sin());
        }
    }
    (cos, sin)
}

/// 就地应用 rotate-half RoPE：`buf` 布局为 `[heads, t, head_dim]`，对应序列位置 `start_pos..start_pos + t`。
pub(super) fn apply_rope_heads(
    buf: &mut [f32],
    heads: usize,
    t: usize,
    start_pos: usize,
    head_dim: usize,
    cos: &[f32],
    sin: &[f32],
) {
    let half = head_dim / 2;
    for h in 0..heads {
        let h_base = h * t * head_dim;
        for i in 0..t {
            let pos = start_pos + i;
            let row = &mut buf[h_base + i * head_dim..h_base + (i + 1) * head_dim];
            let c = &cos[pos * head_dim..(pos + 1) * head_dim];
            let s = &sin[pos * head_dim..(pos + 1) * head_dim];
            for j in 0..half {
                let x1 = row[j];
                let x2 = row[j + half];
                row[j] = x1 * c[j] - x2 * s[j];
                row[j + half] = x2 * c[j + half] + x1 * s[j + half];
            }
        }
    }
}

/// GeGLU 激活：`wi` 布局 `[t, 2 * inter]` → `out[row, j] = gelu_erf(a[j]) * g[j]`，大序列自动并行。
pub(super) fn geglu_erf_into(wi: &[f32], t: usize, inter: usize, out: &mut [f32]) {
    let stride = 2 * inter;
    let total = t * inter;
    if total >= 16_384 && rayon::current_num_threads() > 1 {
        out[..total]
            .par_chunks_mut(inter)
            .enumerate()
            .for_each(|(row, dst)| {
                let src = &wi[row * stride..(row + 1) * stride];
                dst.copy_from_slice(&src[..inter]);
                gelu_erf_inplace(dst);
                let gate = &src[inter..stride];
                for i in 0..inter {
                    dst[i] *= gate[i];
                }
            });
    } else {
        for row in 0..t {
            let src = &wi[row * stride..(row + 1) * stride];
            let dst = &mut out[row * inter..(row + 1) * inter];
            dst.copy_from_slice(&src[..inter]);
            gelu_erf_inplace(dst);
            let gate = &src[inter..stride];
            for i in 0..inter {
                dst[i] *= gate[i];
            }
        }
    }
}

/// 拆分 QKV：`qkv` 为 `[t, 3 * width]`（先 Q、再 K、再 V），拆到 `q, k, v`（各 `[heads, t, head_dim]`）。
pub(super) fn split_qkv(
    qkv: &[f32],
    t: usize,
    heads: usize,
    head_dim: usize,
    q: &mut [f32],
    k: &mut [f32],
    v: &mut [f32],
) {
    let width = heads * head_dim;
    let row_stride = 3 * width;
    for pos in 0..t {
        let base = pos * row_stride;
        for h in 0..heads {
            let dst_off = (h * t + pos) * head_dim;
            let h_off = h * head_dim;
            q[dst_off..dst_off + head_dim]
                .copy_from_slice(&qkv[base + h_off..base + h_off + head_dim]);
            k[dst_off..dst_off + head_dim]
                .copy_from_slice(&qkv[base + width + h_off..base + width + h_off + head_dim]);
            v[dst_off..dst_off + head_dim].copy_from_slice(
                &qkv[base + 2 * width + h_off..base + 2 * width + h_off + head_dim],
            );
        }
    }
}

/// 快速 5 阶极小极大 `expf`（用于注意力 softmax，输入 `<= 0`，精度 `< 1e-6`）。
#[inline]
pub(super) fn fast_exp_neg(x: f32) -> f32 {
    if x < -87.0 {
        return 0.0;
    }
    let kf = (x * std::f32::consts::LOG2_E).round();
    let r = x - kf * 0.693_145_75 - kf * 1.428_606_8e-6;
    let ep = 1.0
        + r * (1.0
            + r * (0.5
                + r * (0.166_666_67
                    + r * (0.041_666_668 + r * (0.008_333_334 + r * 0.001_388_888_9)))));
    let pow2k = f32::from_bits(((kf as i32 + 127) as u32) << 23);
    ep * pow2k
}

/// 多头注意力（支持前缀 KV 缓存 + 滑窗 + 前缀掩码），大序列时按头并行，输出 `[q_len, heads * head_dim]`。
#[allow(clippy::too_many_arguments)]
pub(super) fn attend_into(
    q: &[f32],
    prefix_kv: Option<(&[f32], &[f32], usize)>,
    k: &[f32],
    v: &[f32],
    heads: usize,
    q_len: usize,
    q_start: usize,
    head_dim: usize,
    prefix_block: Option<usize>,
    window: Option<usize>,
    scores: &mut Vec<f32>,
    out: &mut [f32],
) {
    let scale = 1.0 / (head_dim as f32).sqrt();
    let width = heads * head_dim;
    let total_len = q_start + q_len;
    out[..q_len * width].fill(0.0);

    let out_ptr = SendMutPtr(out.as_mut_ptr());
    let run_head = |h: usize, scores_buf: &mut Vec<f32>| {
        let q_h = &q[h * q_len * head_dim..(h + 1) * q_len * head_dim];
        let k_h = &k[h * q_len * head_dim..(h + 1) * q_len * head_dim];
        let v_h = &v[h * q_len * head_dim..(h + 1) * q_len * head_dim];
        let pref_h = prefix_kv.map(|(pk, pv, plen)| {
            (
                &pk[h * plen * head_dim..(h + 1) * plen * head_dim],
                &pv[h * plen * head_dim..(h + 1) * plen * head_dim],
                plen,
            )
        });

        for i_rel in 0..q_len {
            let i_abs = q_start + i_rel;
            let q_vec = &q_h[i_rel * head_dim..(i_rel + 1) * head_dim];

            let mut j_lo = 0usize;
            let mut j_hi = total_len;
            if let Some(block) = prefix_block
                && i_abs < block
            {
                j_hi = j_hi.min(block);
            }
            if let Some(w) = window {
                j_lo = j_lo.max(i_abs.saturating_sub(w));
                j_hi = j_hi.min(i_abs + w + 1);
            }
            let span = j_hi.saturating_sub(j_lo);
            if span == 0 {
                continue;
            }
            scores_buf.clear();
            scores_buf.reserve(span);
            let mut max_s = f32::NEG_INFINITY;

            if let Some((pk_h, _, plen)) = pref_h {
                let p_hi = j_hi.min(plen);
                for j in j_lo..p_hi {
                    let s = dot_f32(q_vec, &pk_h[j * head_dim..(j + 1) * head_dim]) * scale;
                    if s > max_s {
                        max_s = s;
                    }
                    scores_buf.push(s);
                }
                let s_lo = j_lo.max(q_start);
                for j in s_lo..j_hi {
                    let jr = j - q_start;
                    let s = dot_f32(q_vec, &k_h[jr * head_dim..(jr + 1) * head_dim]) * scale;
                    if s > max_s {
                        max_s = s;
                    }
                    scores_buf.push(s);
                }
            } else {
                for j in j_lo..j_hi {
                    let s = dot_f32(q_vec, &k_h[j * head_dim..(j + 1) * head_dim]) * scale;
                    if s > max_s {
                        max_s = s;
                    }
                    scores_buf.push(s);
                }
            }

            let mut sum_exp = 0.0f32;
            for s in scores_buf.iter_mut() {
                let e = fast_exp_neg(*s - max_s);
                *s = e;
                sum_exp += e;
            }
            let inv_sum = 1.0 / sum_exp;
            // SAFETY: 每个头 h 独享 [i_rel * width + h * head_dim .. +head_dim]，各头绝不重叠
            let dst = unsafe { out_ptr.slice_mut(i_rel * width + h * head_dim, head_dim) };

            if let Some((_, pv_h, plen)) = pref_h {
                let p_hi = j_hi.min(plen);
                let mut idx = 0usize;
                for j in j_lo..p_hi {
                    let w = scores_buf[idx] * inv_sum;
                    idx += 1;
                    axpy_f32(dst, &pv_h[j * head_dim..(j + 1) * head_dim], w);
                }
                let s_lo = j_lo.max(q_start);
                for j in s_lo..j_hi {
                    let jr = j - q_start;
                    let w = scores_buf[idx] * inv_sum;
                    idx += 1;
                    axpy_f32(dst, &v_h[jr * head_dim..(jr + 1) * head_dim], w);
                }
            } else {
                for (idx, j) in (j_lo..j_hi).enumerate() {
                    let w = scores_buf[idx] * inv_sum;
                    axpy_f32(dst, &v_h[j * head_dim..(j + 1) * head_dim], w);
                }
            }
        }
    };

    if heads * q_len * total_len >= 16_384 && rayon::current_num_threads() > 1 {
        (0..heads)
            .into_par_iter()
            .for_each_init(|| Vec::with_capacity(total_len), |buf, h| run_head(h, buf));
    } else {
        for h in 0..heads {
            run_head(h, scores);
        }
    }
}
