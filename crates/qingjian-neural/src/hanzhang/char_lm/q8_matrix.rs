//! 按 32 个一块量化成 int8 的权重矩阵（与 GGML 的 Q8_0 同一种分块：每块一个缩放 = 块内最大绝对值 / 127）。
//!
//! 乘法路径对输入激活同样按 32 块动态量化为 Q8_0（取值严格落在 `[-127, 127]`），
//! 再在 x86_64（AVX2 + FMA）与 aarch64（NEON / dotprod）上做 4 路激活分块（1×4 寄存器复用）的
//! int8×int8 点积：每块权重只从内存载入一次就同时服务 4 条输入行，显著降低内存带宽并消除中间转置与偏置拷贝。

use rayon::prelude::{IndexedParallelIterator, ParallelIterator, ParallelSliceMut};

/// 每块的元素数。
const BLOCK: usize = 32;

pub(crate) struct Q8Matrix {
    /// 输出维（原权重的行数）。
    rows: usize,

    /// 输入维，是 [`BLOCK`] 的倍数。
    cols: usize,

    weights: Vec<i8>,

    /// `rows × cols / BLOCK` 个块各自的缩放。
    scales: Vec<f32>,
}

impl Q8Matrix {
    /// 本机能跑快速路径（x86_64 AVX2+FMA 或 aarch64 NEON/dotprod）。
    pub fn supported() -> bool {
        #[cfg(target_arch = "x86_64")]
        {
            is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma")
        }
        #[cfg(target_arch = "aarch64")]
        {
            true
        }
        #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
        {
            false
        }
    }

    /// `weight` 是行优先的 `rows × cols`；`cols` 不是 [`BLOCK`] 的倍数时返回 `None`。
    pub fn quantize(weight: &[f32], rows: usize, cols: usize) -> Option<Self> {
        if !cols.is_multiple_of(BLOCK) || weight.len() != rows * cols {
            return None;
        }
        let mut weights = Vec::new();
        let mut scales = Vec::new();
        quantize_rows_into(weight, &mut weights, &mut scales);
        Some(Self {
            rows,
            cols,
            weights,
            scales,
        })
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    /// 把 `row` 这一行的权重还原成 f32 写进 `out`（长度 = [`Self::cols`]）。查词嵌入表用，
    /// 每次只还原要查的那几行，不必把整张表展开。
    pub fn row_into(&self, row: usize, out: &mut [f32]) {
        let blocks = self.cols / BLOCK;
        let dequantize = dequantize_kernel();
        dequantize(
            &self.weights[row * self.cols..(row + 1) * self.cols],
            &self.scales[row * blocks..(row + 1) * blocks],
            out,
        );
    }

    /// `x`（行优先 `m × cols`）乘权重的转置，返回行优先的 `m × rows`。
    #[cfg(test)]
    pub fn matmul(&self, x: &[f32], m: usize) -> Vec<f32> {
        self.matmul_with_bias(x, m, None)
    }

    /// `x`（行优先 `m × cols`）乘权重的转置并可选融合加上长度为 `rows` 的偏置，返回行优先的 `m × rows`。
    pub fn matmul_with_bias(&self, x: &[f32], m: usize, bias: Option<&[f32]>) -> Vec<f32> {
        let mut xq = Vec::new();
        let mut xs = Vec::new();
        let mut out = vec![0f32; m * self.rows];
        self.matmul_into(x, m, bias, &mut xq, &mut xs, &mut out);
        out
    }

    /// 零额外分配版本：复用调用方提供的 `xq`、`xs`、`scratch` 与 `out`（长度 = `m * rows`）。
    #[allow(clippy::too_many_arguments)]
    pub fn matmul_into_with_scratch(
        &self,
        x: &[f32],
        m: usize,
        bias: Option<&[f32]>,
        xq: &mut Vec<i8>,
        xs: &mut Vec<f32>,
        scratch: &mut Vec<f32>,
        out: &mut [f32],
    ) {
        debug_assert_eq!(x.len(), m * self.cols);
        debug_assert_eq!(out.len(), m * self.rows);
        if let Some(b) = bias {
            debug_assert_eq!(b.len(), self.rows);
        }
        if m == 0 {
            return;
        }
        quantize_rows_into(x, xq, xs);
        self.matmul_quantized_into(xq, xs, m, bias, scratch, out);
    }

    /// 零额外分配版本（自动分配临时转置缓冲）。
    pub fn matmul_into(
        &self,
        x: &[f32],
        m: usize,
        bias: Option<&[f32]>,
        xq: &mut Vec<i8>,
        xs: &mut Vec<f32>,
        out: &mut [f32],
    ) {
        let mut scratch = Vec::new();
        self.matmul_into_with_scratch(x, m, bias, xq, xs, &mut scratch, out);
    }

    /// 输入激活已量化为 Q8_0 时的矩阵乘。
    pub fn matmul_quantized_into(
        &self,
        xq: &[i8],
        xs: &[f32],
        m: usize,
        bias: Option<&[f32]>,
        scratch: &mut Vec<f32>,
        out: &mut [f32],
    ) {
        let cols = self.cols;
        let rows = self.rows;
        let blocks = cols / BLOCK;
        let dot1 = dot_q8_kernel();
        let dot4 = dot_q8_4x_kernel();
        let rows_per_task = (rows / 8).clamp(32, 256);

        if m == 1 {
            out.par_chunks_mut(rows_per_task)
                .enumerate()
                .for_each(|(task, dst_chunk)| {
                    let row_start = task * rows_per_task;
                    for (offset, dst) in dst_chunk.iter_mut().enumerate() {
                        let row = row_start + offset;
                        let w_row = &self.weights[row * cols..(row + 1) * cols];
                        let ws_row = &self.scales[row * blocks..(row + 1) * blocks];
                        let mut v = dot1(w_row, ws_row, xq, xs);
                        if let Some(b) = bias {
                            v += b[row];
                        }
                        *dst = v;
                    }
                });
            return;
        }

        let needed = rows * m;
        if scratch.len() < needed {
            scratch.resize(needed, 0.0);
        }
        let transposed = &mut scratch[..needed];
        transposed
            .par_chunks_mut(rows_per_task * m)
            .enumerate()
            .for_each(|(task, chunk)| {
                let row_start = task * rows_per_task;
                for (offset, out_row) in chunk.chunks_exact_mut(m).enumerate() {
                    let row = row_start + offset;
                    let w_row = &self.weights[row * cols..(row + 1) * cols];
                    let ws_row = &self.scales[row * blocks..(row + 1) * blocks];
                    let b_val = bias.map_or(0.0, |b| b[row]);
                    let mut i = 0;
                    while i + 4 <= m {
                        let x0 = &xq[i * cols..(i + 1) * cols];
                        let x1 = &xq[(i + 1) * cols..(i + 2) * cols];
                        let x2 = &xq[(i + 2) * cols..(i + 3) * cols];
                        let x3 = &xq[(i + 3) * cols..(i + 4) * cols];
                        let s0 = &xs[i * blocks..(i + 1) * blocks];
                        let s1 = &xs[(i + 1) * blocks..(i + 2) * blocks];
                        let s2 = &xs[(i + 2) * blocks..(i + 3) * blocks];
                        let s3 = &xs[(i + 3) * blocks..(i + 4) * blocks];
                        let vals = dot4(w_row, ws_row, [x0, x1, x2, x3], [s0, s1, s2, s3]);
                        out_row[i] = vals[0] + b_val;
                        out_row[i + 1] = vals[1] + b_val;
                        out_row[i + 2] = vals[2] + b_val;
                        out_row[i + 3] = vals[3] + b_val;
                        i += 4;
                    }
                    while i < m {
                        let x_row = &xq[i * cols..(i + 1) * cols];
                        let xs_row = &xs[i * blocks..(i + 1) * blocks];
                        out_row[i] = dot1(w_row, ws_row, x_row, xs_row) + b_val;
                        i += 1;
                    }
                }
            });

        if m <= 8 {
            for (row, column) in transposed.chunks_exact(m).enumerate() {
                for (i, &v) in column.iter().enumerate() {
                    out[i * rows + row] = v;
                }
            }
        } else {
            const TILE: usize = 32;
            for r0 in (0..rows).step_by(TILE) {
                let r1 = (r0 + TILE).min(rows);
                for c0 in (0..m).step_by(TILE) {
                    let c1 = (c0 + TILE).min(m);
                    for r in r0..r1 {
                        let src = r * m;
                        for c in c0..c1 {
                            out[c * rows + r] = transposed[src + c];
                        }
                    }
                }
            }
        }
    }
}

/// 将长度为 `BLOCK` 倍数的 f32 切片量化为 Q8_0（每 32 个一块，值域 `[-127, 127]`），复用输出缓冲。
pub(crate) fn quantize_rows_into(values: &[f32], quantized: &mut Vec<i8>, scales: &mut Vec<f32>) {
    quantized.clear();
    quantized.reserve(values.len());
    scales.clear();
    scales.reserve(values.len() / BLOCK);
    for block in values.as_chunks::<BLOCK>().0 {
        let mut max = 0.0f32;
        for &v in block {
            let a = v.abs();
            if a > max {
                max = a;
            }
        }
        let scale = max / 127.0;
        let inverse = if scale > 0.0 { 1.0 / scale } else { 0.0 };
        for &v in block {
            quantized.push((v * inverse).round().clamp(-127.0, 127.0) as i8);
        }
        scales.push(scale);
    }
}

/// 一行 int8 权重按块缩放还原成 f32。
type Dequantize = fn(&[i8], &[f32], &mut [f32]);

/// 两段等长 Q8_0 向量（长度是 [`BLOCK`] 倍数）的点积。
type DotQ8 = fn(&[i8], &[f32], &[i8], &[f32]) -> f32;

/// 一行权重同时对 4 行激活做 Q8_0 点积（1×4 权重寄存器复用）。
type DotQ8x4 = fn(&[i8], &[f32], [&[i8]; 4], [&[f32]; 4]) -> [f32; 4];

fn dequantize_kernel() -> Dequantize {
    #[cfg(target_arch = "x86_64")]
    if Q8Matrix::supported() {
        return avx2::dequantize_checked;
    }
    #[cfg(target_arch = "aarch64")]
    {
        neon::dequantize
    }
    #[cfg(not(target_arch = "aarch64"))]
    scalar_dequantize
}

fn dot_q8_kernel() -> DotQ8 {
    #[cfg(target_arch = "x86_64")]
    if Q8Matrix::supported() {
        return avx2::dot_q8_checked;
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("dotprod") {
            return neon::dot_q8_dotprod_checked;
        }
        neon::dot_q8_neon
    }
    #[cfg(not(target_arch = "aarch64"))]
    scalar_dot_q8
}

fn dot_q8_4x_kernel() -> DotQ8x4 {
    #[cfg(target_arch = "x86_64")]
    if Q8Matrix::supported() {
        return avx2::dot_q8_4x_checked;
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("dotprod") {
            return neon::dot_q8_4x_dotprod_checked;
        }
        neon::dot_q8_4x_neon
    }
    #[cfg(not(target_arch = "aarch64"))]
    scalar_dot_q8_4x
}

#[cfg(any(test, not(target_arch = "aarch64")))]
fn scalar_dequantize(w: &[i8], scales: &[f32], out: &mut [f32]) {
    for ((w, out), &scale) in w
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .zip(out.as_chunks_mut::<BLOCK>().0)
        .zip(scales)
    {
        for (&w, out) in w.iter().zip(out) {
            *out = f32::from(w) * scale;
        }
    }
}

#[cfg(any(test, not(target_arch = "aarch64")))]
fn scalar_dot_q8(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
    let mut sum = 0.0f32;
    for (((wb, xb), &w_scale), &x_scale) in w
        .as_chunks::<BLOCK>()
        .0
        .iter()
        .zip(x.as_chunks::<BLOCK>().0)
        .zip(ws)
        .zip(xs)
    {
        let mut block_sum = 0i32;
        for (&a, &b) in wb.iter().zip(xb) {
            block_sum += i32::from(a) * i32::from(b);
        }
        sum += (block_sum as f32) * (w_scale * x_scale);
    }
    sum
}

#[cfg(not(target_arch = "aarch64"))]
fn scalar_dot_q8_4x(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
    [
        scalar_dot_q8(w, ws, x[0], xs[0]),
        scalar_dot_q8(w, ws, x[1], xs[1]),
        scalar_dot_q8(w, ws, x[2], xs[2]),
        scalar_dot_q8(w, ws, x[3], xs[3]),
    ]
}

#[cfg(target_arch = "aarch64")]
mod neon {
    use std::arch::aarch64::{
        vaddvq_f32, vaddvq_s32, vcvtq_f32_s32, vdotq_s32, vdupq_n_f32, vdupq_n_s32, vfmaq_f32,
        vget_high_s8, vget_high_s16, vget_low_s8, vget_low_s16, vld1q_f32, vld1q_s8, vmlal_s8,
        vmovl_s8, vmovl_s16, vmull_s8, vmulq_f32, vpaddlq_s16, vpaddq_s32, vst1q_f32,
    };

    use super::BLOCK;

    pub(super) fn dequantize(w: &[i8], scales: &[f32], out: &mut [f32]) {
        // SAFETY: aarch64 标配 NEON；长度均为 BLOCK 的倍数。
        unsafe { dequantize_neon(w, scales, out) }
    }

    #[target_feature(enable = "neon")]
    unsafe fn dequantize_neon(w: &[i8], scales: &[f32], out: &mut [f32]) {
        for (b, &scale) in scales.iter().enumerate() {
            let vscale = vdupq_n_f32(scale);
            let base = b * BLOCK;
            for half in 0..2 {
                let at = base + half * 16;
                // SAFETY: at + 16 <= w.len() == out.len()
                unsafe {
                    let v8 = vld1q_s8(w.as_ptr().add(at));
                    let lo16 = vmovl_s8(vget_low_s8(v8));
                    let hi16 = vmovl_s8(vget_high_s8(v8));
                    let f0 = vmulq_f32(vcvtq_f32_s32(vmovl_s16(vget_low_s16(lo16))), vscale);
                    let f1 = vmulq_f32(vcvtq_f32_s32(vmovl_s16(vget_high_s16(lo16))), vscale);
                    let f2 = vmulq_f32(vcvtq_f32_s32(vmovl_s16(vget_low_s16(hi16))), vscale);
                    let f3 = vmulq_f32(vcvtq_f32_s32(vmovl_s16(vget_high_s16(hi16))), vscale);
                    vst1q_f32(out.as_mut_ptr().add(at), f0);
                    vst1q_f32(out.as_mut_ptr().add(at + 4), f1);
                    vst1q_f32(out.as_mut_ptr().add(at + 8), f2);
                    vst1q_f32(out.as_mut_ptr().add(at + 12), f3);
                }
            }
        }
    }

    /// 仅在检测到 `dotprod` 指令后调用。
    pub(super) fn dot_q8_dotprod_checked(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        // SAFETY: dot_q8_kernel 已运行时检查 dotprod。
        unsafe { dot_q8_dotprod(w, ws, x, xs) }
    }

    /// 纯向量归约版 dotprod：每轮处理 4 块（128 元素），用 `vpaddq_s32 + vcvtq_f32_s32 + vfmaq_f32`
    /// 全程留在 NEON 寄存器，避免循环内 `vaddvq_s32` 跨寄存器组停顿。
    #[target_feature(enable = "neon,dotprod")]
    unsafe fn dot_q8_dotprod(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        let blocks = ws.len();
        let zero = vdupq_n_s32(0);
        let mut acc_f = vdupq_n_f32(0.0);
        let mut b = 0;
        while b + 4 <= blocks {
            let at0 = b * BLOCK;
            let at1 = at0 + BLOCK;
            let at2 = at1 + BLOCK;
            let at3 = at2 + BLOCK;
            // SAFETY: at3 + BLOCK <= w.len() == x.len() && b + 4 <= ws.len() == xs.len()
            unsafe {
                let a0 = vdotq_s32(
                    vdotq_s32(
                        zero,
                        vld1q_s8(w.as_ptr().add(at0)),
                        vld1q_s8(x.as_ptr().add(at0)),
                    ),
                    vld1q_s8(w.as_ptr().add(at0 + 16)),
                    vld1q_s8(x.as_ptr().add(at0 + 16)),
                );
                let a1 = vdotq_s32(
                    vdotq_s32(
                        zero,
                        vld1q_s8(w.as_ptr().add(at1)),
                        vld1q_s8(x.as_ptr().add(at1)),
                    ),
                    vld1q_s8(w.as_ptr().add(at1 + 16)),
                    vld1q_s8(x.as_ptr().add(at1 + 16)),
                );
                let a2 = vdotq_s32(
                    vdotq_s32(
                        zero,
                        vld1q_s8(w.as_ptr().add(at2)),
                        vld1q_s8(x.as_ptr().add(at2)),
                    ),
                    vld1q_s8(w.as_ptr().add(at2 + 16)),
                    vld1q_s8(x.as_ptr().add(at2 + 16)),
                );
                let a3 = vdotq_s32(
                    vdotq_s32(
                        zero,
                        vld1q_s8(w.as_ptr().add(at3)),
                        vld1q_s8(x.as_ptr().add(at3)),
                    ),
                    vld1q_s8(w.as_ptr().add(at3 + 16)),
                    vld1q_s8(x.as_ptr().add(at3 + 16)),
                );
                let sums_i32 = vpaddq_s32(vpaddq_s32(a0, a1), vpaddq_s32(a2, a3));
                let scales =
                    vmulq_f32(vld1q_f32(ws.as_ptr().add(b)), vld1q_f32(xs.as_ptr().add(b)));
                acc_f = vfmaq_f32(acc_f, vcvtq_f32_s32(sums_i32), scales);
            }
            b += 4;
        }
        let mut sum = vaddvq_f32(acc_f);
        while b < blocks {
            let at = b * BLOCK;
            // SAFETY: at + BLOCK <= w.len() == x.len()
            unsafe {
                let acc = vdotq_s32(
                    vdotq_s32(
                        zero,
                        vld1q_s8(w.as_ptr().add(at)),
                        vld1q_s8(x.as_ptr().add(at)),
                    ),
                    vld1q_s8(w.as_ptr().add(at + 16)),
                    vld1q_s8(x.as_ptr().add(at + 16)),
                );
                sum += (vaddvq_s32(acc) as f32) * (*ws.get_unchecked(b) * *xs.get_unchecked(b));
            }
            b += 1;
        }
        sum
    }

    /// 1×4 权重寄存器复用 + 纯 NEON 向量归约：每块权重载入一次，同时对 4 条激活行做 dotprod，
    /// 4 路结果全部用 `vpaddq_s32 + vcvtq_f32_s32 + vfmaq_f32` 留在单条 `float32x4_t` 累加器里。
    pub(super) fn dot_q8_4x_dotprod_checked(
        w: &[i8],
        ws: &[f32],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [f32; 4] {
        // SAFETY: dot_q8_4x_kernel 已运行时检查 dotprod。
        unsafe { dot_q8_4x_dotprod(w, ws, x, xs) }
    }

    #[target_feature(enable = "neon,dotprod")]
    unsafe fn dot_q8_4x_dotprod(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
        let zero = vdupq_n_s32(0);
        let mut acc_f = vdupq_n_f32(0.0);
        for b in 0..ws.len() {
            let at = b * BLOCK;
            // SAFETY: at + BLOCK <= w.len() == x[k].len()
            unsafe {
                let w0 = vld1q_s8(w.as_ptr().add(at));
                let w1 = vld1q_s8(w.as_ptr().add(at + 16));
                let w_scale = vdupq_n_f32(*ws.get_unchecked(b));

                let a0 = vdotq_s32(
                    vdotq_s32(zero, w0, vld1q_s8(x[0].as_ptr().add(at))),
                    w1,
                    vld1q_s8(x[0].as_ptr().add(at + 16)),
                );
                let a1 = vdotq_s32(
                    vdotq_s32(zero, w0, vld1q_s8(x[1].as_ptr().add(at))),
                    w1,
                    vld1q_s8(x[1].as_ptr().add(at + 16)),
                );
                let a2 = vdotq_s32(
                    vdotq_s32(zero, w0, vld1q_s8(x[2].as_ptr().add(at))),
                    w1,
                    vld1q_s8(x[2].as_ptr().add(at + 16)),
                );
                let a3 = vdotq_s32(
                    vdotq_s32(zero, w0, vld1q_s8(x[3].as_ptr().add(at))),
                    w1,
                    vld1q_s8(x[3].as_ptr().add(at + 16)),
                );

                let sums_i32 = vpaddq_s32(vpaddq_s32(a0, a1), vpaddq_s32(a2, a3));
                let xs_arr = [
                    *xs[0].get_unchecked(b),
                    *xs[1].get_unchecked(b),
                    *xs[2].get_unchecked(b),
                    *xs[3].get_unchecked(b),
                ];
                let scales = vmulq_f32(w_scale, vld1q_f32(xs_arr.as_ptr()));
                acc_f = vfmaq_f32(acc_f, vcvtq_f32_s32(sums_i32), scales);
            }
        }
        let mut out = [0.0f32; 4];
        // SAFETY: out 长度恰好为 4
        unsafe { vst1q_f32(out.as_mut_ptr(), acc_f) };
        out
    }

    /// 不依赖 dotprod 的基线 NEON 回退路径。
    pub(super) fn dot_q8_neon(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        // SAFETY: aarch64 标配 NEON。
        unsafe { dot_q8_neon_inner(w, ws, x, xs) }
    }

    pub(super) fn dot_q8_4x_neon(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
        [
            dot_q8_neon(w, ws, x[0], xs[0]),
            dot_q8_neon(w, ws, x[1], xs[1]),
            dot_q8_neon(w, ws, x[2], xs[2]),
            dot_q8_neon(w, ws, x[3], xs[3]),
        ]
    }

    #[target_feature(enable = "neon")]
    unsafe fn dot_q8_neon_inner(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        let mut sum = 0.0f32;
        for b in 0..ws.len() {
            let at = b * BLOCK;
            // SAFETY: at + BLOCK <= w.len() == x.len()
            unsafe {
                let w0 = vld1q_s8(w.as_ptr().add(at));
                let w1 = vld1q_s8(w.as_ptr().add(at + 16));
                let x0 = vld1q_s8(x.as_ptr().add(at));
                let x1 = vld1q_s8(x.as_ptr().add(at + 16));
                let p0 = vmlal_s8(
                    vmull_s8(vget_low_s8(w0), vget_low_s8(x0)),
                    vget_high_s8(w0),
                    vget_high_s8(x0),
                );
                let p1 = vmlal_s8(
                    vmull_s8(vget_low_s8(w1), vget_low_s8(x1)),
                    vget_high_s8(w1),
                    vget_high_s8(x1),
                );
                let s32 = vaddvq_s32(vpaddlq_s16(p0)) + vaddvq_s32(vpaddlq_s16(p1));
                sum += (s32 as f32) * (*ws.get_unchecked(b) * *xs.get_unchecked(b));
            }
        }
        sum
    }
}

#[cfg(target_arch = "x86_64")]
mod avx2 {
    use std::arch::x86_64::{
        __m256, _mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_loadl_epi64, _mm_movehl_ps,
        _mm_shuffle_ps, _mm256_add_ps, _mm256_castps256_ps128, _mm256_cvtepi8_epi32,
        _mm256_cvtepi32_ps, _mm256_extractf128_ps, _mm256_fmadd_ps, _mm256_loadu_si256,
        _mm256_madd_epi16, _mm256_maddubs_epi16, _mm256_mul_ps, _mm256_set1_epi16, _mm256_set1_ps,
        _mm256_setzero_ps, _mm256_sign_epi8, _mm256_storeu_ps,
    };

    use super::BLOCK;

    /// 只经 `dequantize_kernel` 在查过 AVX2 与 FMA 之后取用。
    pub(super) fn dequantize_checked(w: &[i8], scales: &[f32], out: &mut [f32]) {
        // SAFETY：已查过本机支持 AVX2 与 FMA；长度由 matmul 按同一个 cols 切出
        unsafe { dequantize(w, scales, out) }
    }

    /// 只经 `dot_q8_kernel` 在查过 AVX2 与 FMA 之后取用。
    pub(super) fn dot_q8_checked(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        // SAFETY：已查过本机支持 AVX2 与 FMA；输入输出均为 BLOCK 倍数且值域在 [-127, 127]
        unsafe { dot_q8(w, ws, x, xs) }
    }

    /// 只经 `dot_q8_4x_kernel` 在查过 AVX2 与 FMA 之后取用。
    pub(super) fn dot_q8_4x_checked(
        w: &[i8],
        ws: &[f32],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [f32; 4] {
        // SAFETY：同上
        unsafe { dot_q8_4x(w, ws, x, xs) }
    }

    #[target_feature(enable = "avx2,fma")]
    unsafe fn dequantize(w: &[i8], scales: &[f32], out: &mut [f32]) {
        for (b, &scale) in scales.iter().enumerate() {
            let scale = _mm256_set1_ps(scale);
            for part in 0..4 {
                let at = b * BLOCK + part * 8;
                // SAFETY：`at + 8 <= w.len() == out.len()`（块数 × BLOCK = cols）
                unsafe {
                    let bytes = _mm_loadl_epi64(w.as_ptr().add(at).cast());
                    let values = _mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(bytes));
                    _mm256_storeu_ps(out.as_mut_ptr().add(at), _mm256_mul_ps(values, scale));
                }
            }
        }
    }

    /// Q8_0 × Q8_0 AVX2 点积：每次处理 32 字节一整块，无须把权重反量化成 f32。
    /// 权重与激活值域均在 `[-127, 127]`，`maddubs_epi16` 成对乘加最大 `2 × 127 × 127 = 32258 < 32767`，无溢出。
    #[target_feature(enable = "avx2,fma")]
    unsafe fn dot_q8(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        let ones = _mm256_set1_epi16(1);
        let mut acc = _mm256_setzero_ps();
        for b in 0..ws.len() {
            let at = b * BLOCK;
            // SAFETY: at + 32 <= w.len() == x.len()
            unsafe {
                let wv = _mm256_loadu_si256(w.as_ptr().add(at).cast());
                let xv = _mm256_loadu_si256(x.as_ptr().add(at).cast());
                let aw = _mm256_sign_epi8(wv, wv);
                let sx = _mm256_sign_epi8(xv, wv);
                let prod16 = _mm256_maddubs_epi16(aw, sx);
                let prod32 = _mm256_madd_epi16(prod16, ones);
                let scale = _mm256_set1_ps(*ws.get_unchecked(b) * *xs.get_unchecked(b));
                acc = _mm256_fmadd_ps(_mm256_cvtepi32_ps(prod32), scale, acc);
            }
        }
        horizontal_sum(acc)
    }

    /// 1×4 权重寄存器复用：每 32 字节权重与 `|w|` 只载入计算一次，同时服务 4 条激活行。
    #[target_feature(enable = "avx2,fma")]
    unsafe fn dot_q8_4x(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
        let ones = _mm256_set1_epi16(1);
        let mut acc0 = _mm256_setzero_ps();
        let mut acc1 = _mm256_setzero_ps();
        let mut acc2 = _mm256_setzero_ps();
        let mut acc3 = _mm256_setzero_ps();
        for b in 0..ws.len() {
            let at = b * BLOCK;
            // SAFETY: at + 32 <= w.len() == x[k].len()
            unsafe {
                let wv = _mm256_loadu_si256(w.as_ptr().add(at).cast());
                let aw = _mm256_sign_epi8(wv, wv);
                let w_scale = *ws.get_unchecked(b);

                let sx0 = _mm256_sign_epi8(_mm256_loadu_si256(x[0].as_ptr().add(at).cast()), wv);
                let p0 = _mm256_madd_epi16(_mm256_maddubs_epi16(aw, sx0), ones);
                acc0 = _mm256_fmadd_ps(
                    _mm256_cvtepi32_ps(p0),
                    _mm256_set1_ps(w_scale * *xs[0].get_unchecked(b)),
                    acc0,
                );

                let sx1 = _mm256_sign_epi8(_mm256_loadu_si256(x[1].as_ptr().add(at).cast()), wv);
                let p1 = _mm256_madd_epi16(_mm256_maddubs_epi16(aw, sx1), ones);
                acc1 = _mm256_fmadd_ps(
                    _mm256_cvtepi32_ps(p1),
                    _mm256_set1_ps(w_scale * *xs[1].get_unchecked(b)),
                    acc1,
                );

                let sx2 = _mm256_sign_epi8(_mm256_loadu_si256(x[2].as_ptr().add(at).cast()), wv);
                let p2 = _mm256_madd_epi16(_mm256_maddubs_epi16(aw, sx2), ones);
                acc2 = _mm256_fmadd_ps(
                    _mm256_cvtepi32_ps(p2),
                    _mm256_set1_ps(w_scale * *xs[2].get_unchecked(b)),
                    acc2,
                );

                let sx3 = _mm256_sign_epi8(_mm256_loadu_si256(x[3].as_ptr().add(at).cast()), wv);
                let p3 = _mm256_madd_epi16(_mm256_maddubs_epi16(aw, sx3), ones);
                acc3 = _mm256_fmadd_ps(
                    _mm256_cvtepi32_ps(p3),
                    _mm256_set1_ps(w_scale * *xs[3].get_unchecked(b)),
                    acc3,
                );
            }
        }
        [
            horizontal_sum(acc0),
            horizontal_sum(acc1),
            horizontal_sum(acc2),
            horizontal_sum(acc3),
        ]
    }

    #[target_feature(enable = "avx2,fma")]
    fn horizontal_sum(v: __m256) -> f32 {
        let low = _mm256_castps256_ps128(v);
        let high = _mm256_extractf128_ps(v, 1);
        let quad = _mm_add_ps(low, high);
        let pair = _mm_add_ps(quad, _mm_movehl_ps(quad, quad));
        let single = _mm_add_ss(pair, _mm_shuffle_ps(pair, pair, 0b01));
        _mm_cvtss_f32(single)
    }
}

#[cfg(test)]
mod tests {
    use super::{Q8Matrix, quantize_rows_into, scalar_dequantize, scalar_dot_q8};

    /// 量化后的乘积与 f32 相差在量化误差内；1×1 与 1×4 快速路径、偏置融合均与标量路径一致。
    #[test]
    fn matmul_tracks_the_float_product() {
        let (rows, cols, m) = (70, 96, 5);
        let weight: Vec<f32> = (0..rows * cols)
            .map(|i| ((i * 37 % 101) as f32 - 50.0) / 40.0)
            .collect();
        let x: Vec<f32> = (0..m * cols)
            .map(|i| ((i * 13 % 29) as f32 - 14.0) / 10.0)
            .collect();
        let bias: Vec<f32> = (0..rows).map(|i| (i as f32 - 35.0) * 0.01).collect();
        let q = Q8Matrix::quantize(&weight, rows, cols).unwrap();
        let got = q.matmul(&x, m);
        let got_biased = q.matmul_with_bias(&x, m, Some(&bias));
        let got_single = q.matmul_with_bias(&x[..cols], 1, Some(&bias));
        let mut xq = Vec::new();
        let mut xs = Vec::new();
        quantize_rows_into(&x, &mut xq, &mut xs);
        let blocks = cols / 32;
        for i in 0..m {
            for j in 0..rows {
                let xi = &x[i * cols..(i + 1) * cols];
                let exact: f32 = xi
                    .iter()
                    .zip(&weight[j * cols..(j + 1) * cols])
                    .map(|(a, b)| a * b)
                    .sum();
                let scalar = scalar_dot_q8(
                    &q.weights[j * cols..(j + 1) * cols],
                    &q.scales[j * blocks..(j + 1) * blocks],
                    &xq[i * cols..(i + 1) * cols],
                    &xs[i * blocks..(i + 1) * blocks],
                );
                let fast = got[i * rows + j];
                let bound: f32 = xi.iter().map(|a| a.abs() * 3.0 / 254.0).sum::<f32>() + 0.05;
                assert!((fast - exact).abs() <= bound, "{i},{j}: {fast} vs {exact}");
                assert!((fast - scalar).abs() < 1e-3, "{i},{j}: {fast} vs {scalar}");
                assert!(
                    (got_biased[i * rows + j] - (fast + bias[j])).abs() < 1e-4,
                    "bias mismatch at {i},{j}"
                );
                if i == 0 {
                    assert!(
                        (got_single[j] - got_biased[j]).abs() < 1e-4,
                        "m=1 path mismatch at {j}"
                    );
                }
            }
        }
        let mut deq_fast = vec![0f32; cols];
        let mut deq_scalar = vec![0f32; cols];
        q.row_into(3, &mut deq_fast);
        scalar_dequantize(
            &q.weights[3 * cols..4 * cols],
            &q.scales[3 * blocks..4 * blocks],
            &mut deq_scalar,
        );
        for (a, b) in deq_fast.iter().zip(&deq_scalar) {
            assert!((a - b).abs() < 1e-5, "dequantize mismatch: {a} vs {b}");
        }
        assert!(Q8Matrix::quantize(&weight, rows * 2, cols / 2).is_none());
    }
}
