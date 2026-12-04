//! 按 32 个一块量化成 int8 的权重矩阵（与 GGML 的 Q8_0 同一种分块：每块一个缩放 = 块内最大绝对值 / 127）。
//!
//! 乘法路径对输入激活同样按 32 块动态量化为 Q8_0（取值严格落在 `[-127, 127]`），
//! 再在 x86_64（AVX2 + FMA）与 aarch64（NEON / dotprod）上采用 4×4 / 4×1 微内核：
//! - 每次同时计算 4 行权重 × 4 行激活（或 4 行权重 × 1 行激活），将激活与权重的内存加载各减少 4 倍；
//! - 各并行任务按不重叠的输出列区间直接写回行优先 `out`，彻底消除中间转置缓冲与转置拷贝。

use rayon::prelude::{
    IndexedParallelIterator, IntoParallelIterator, ParallelIterator, ParallelSliceMut,
};

/// 每块的元素数。
const BLOCK: usize = 32;

/// 仅用于多线程写入互不重叠列区间的原始指针包装。
#[derive(Clone, Copy)]
struct SendMutPtr(*mut f32);

// SAFETY: 调用方保证每个 rayon 任务仅写入各自专属且互不重叠的 `[row_start..row_end]` 列区间。
unsafe impl Send for SendMutPtr {}
unsafe impl Sync for SendMutPtr {}

impl SendMutPtr {
    #[inline]
    unsafe fn write(self, offset: usize, val: f32) {
        // SAFETY: 由调用方保证 offset 在边界内且无并发写冲突。
        unsafe { *self.0.add(offset) = val };
    }
}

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

    /// 零额外分配版本：复用调用方提供的 `xq`、`xs`，并直接写回行优先 `out`（长度 = `m * rows`）。
    pub fn matmul_into(
        &self,
        x: &[f32],
        m: usize,
        bias: Option<&[f32]>,
        xq: &mut Vec<i8>,
        xs: &mut Vec<f32>,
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
        self.matmul_quantized_into(xq, xs, m, bias, out);
    }

    /// 仅对指定的 `row_indices` 行计算 `m × row_indices.len()` 的矩阵乘（行优先写入 `out`），
    /// 复用 4×4 / 4×1 微内核；用于端侧字音约束下对输出层 `head` 做行剪枝（数百行替代全量词表）。
    pub fn matmul_rows_into(
        &self,
        x: &[f32],
        m: usize,
        row_indices: &[u32],
        xq: &mut Vec<i8>,
        xs: &mut Vec<f32>,
        out: &mut [f32],
    ) {
        let out_rows = row_indices.len();
        debug_assert_eq!(x.len(), m * self.cols);
        debug_assert!(out.len() >= m * out_rows);
        if m == 0 || out_rows == 0 {
            return;
        }
        quantize_rows_into(x, xq, xs);

        let cols = self.cols;
        let blocks = cols / BLOCK;
        let dot1x1 = dot_q8_1x1_kernel();
        let dot4x1 = dot_q8_4x1_kernel();
        let dot1x4 = dot_q8_1x4_kernel();
        let dot4x4 = dot_q8_4x4_kernel();

        let n_threads = rayon::current_num_threads().max(1);
        let serial = n_threads <= 1 || out_rows * cols * m < 1_048_576;
        let rows_per_task = (out_rows.div_ceil(n_threads).clamp(32, 256) + 3) & !3;

        let out_ptr = SendMutPtr(out.as_mut_ptr());
        let run_range = |start: usize, end: usize| {
            let mut idx = start;
            while idx + 4 <= end {
                let r0 = row_indices[idx] as usize;
                let r1 = row_indices[idx + 1] as usize;
                let r2 = row_indices[idx + 2] as usize;
                let r3 = row_indices[idx + 3] as usize;
                let ws = [
                    &self.weights[r0 * cols..(r0 + 1) * cols],
                    &self.weights[r1 * cols..(r1 + 1) * cols],
                    &self.weights[r2 * cols..(r2 + 1) * cols],
                    &self.weights[r3 * cols..(r3 + 1) * cols],
                ];
                let sc = [
                    &self.scales[r0 * blocks..(r0 + 1) * blocks],
                    &self.scales[r1 * blocks..(r1 + 1) * blocks],
                    &self.scales[r2 * blocks..(r2 + 1) * blocks],
                    &self.scales[r3 * blocks..(r3 + 1) * blocks],
                ];
                let mut i = 0;
                while i + 4 <= m {
                    let xs_q = [
                        &xq[i * cols..(i + 1) * cols],
                        &xq[(i + 1) * cols..(i + 2) * cols],
                        &xq[(i + 2) * cols..(i + 3) * cols],
                        &xq[(i + 3) * cols..(i + 4) * cols],
                    ];
                    let xs_s = [
                        &xs[i * blocks..(i + 1) * blocks],
                        &xs[(i + 1) * blocks..(i + 2) * blocks],
                        &xs[(i + 2) * blocks..(i + 3) * blocks],
                        &xs[(i + 3) * blocks..(i + 4) * blocks],
                    ];
                    let tile = dot4x4(ws, sc, xs_q, xs_s);
                    // SAFETY: 每个 task 写入各自专属的 [start..end] 列区间
                    unsafe {
                        for (wi, vals) in tile.iter().enumerate() {
                            for (xi, &val) in vals.iter().enumerate() {
                                out_ptr.write((i + xi) * out_rows + idx + wi, val);
                            }
                        }
                    }
                    i += 4;
                }
                while i < m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let xs_row = &xs[i * blocks..(i + 1) * blocks];
                    let vals = dot4x1(ws, sc, x_row, xs_row);
                    let base = i * out_rows + idx;
                    // SAFETY: 同上
                    unsafe {
                        out_ptr.write(base, vals[0]);
                        out_ptr.write(base + 1, vals[1]);
                        out_ptr.write(base + 2, vals[2]);
                        out_ptr.write(base + 3, vals[3]);
                    }
                    i += 1;
                }
                idx += 4;
            }
            while idx < end {
                let r = row_indices[idx] as usize;
                let w_row = &self.weights[r * cols..(r + 1) * cols];
                let ws_row = &self.scales[r * blocks..(r + 1) * blocks];
                let mut i = 0;
                while i + 4 <= m {
                    let xs_q = [
                        &xq[i * cols..(i + 1) * cols],
                        &xq[(i + 1) * cols..(i + 2) * cols],
                        &xq[(i + 2) * cols..(i + 3) * cols],
                        &xq[(i + 3) * cols..(i + 4) * cols],
                    ];
                    let xs_s = [
                        &xs[i * blocks..(i + 1) * blocks],
                        &xs[(i + 1) * blocks..(i + 2) * blocks],
                        &xs[(i + 2) * blocks..(i + 3) * blocks],
                        &xs[(i + 3) * blocks..(i + 4) * blocks],
                    ];
                    let vals = dot1x4(w_row, ws_row, xs_q, xs_s);
                    // SAFETY: 同上
                    unsafe {
                        out_ptr.write(i * out_rows + idx, vals[0]);
                        out_ptr.write((i + 1) * out_rows + idx, vals[1]);
                        out_ptr.write((i + 2) * out_rows + idx, vals[2]);
                        out_ptr.write((i + 3) * out_rows + idx, vals[3]);
                    }
                    i += 4;
                }
                while i < m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let xs_row = &xs[i * blocks..(i + 1) * blocks];
                    let v = dot1x1(w_row, ws_row, x_row, xs_row);
                    // SAFETY: 同上
                    unsafe {
                        out_ptr.write(i * out_rows + idx, v);
                    }
                    i += 1;
                }
                idx += 1;
            }
        };

        if serial {
            run_range(0, out_rows);
        } else {
            let n_tasks = out_rows.div_ceil(rows_per_task);
            (0..n_tasks).into_par_iter().for_each(|task| {
                let start = task * rows_per_task;
                let end = (start + rows_per_task).min(out_rows);
                run_range(start, end);
            });
        }
    }

    /// 输入激活已量化为 Q8_0 时的矩阵乘：4×4 / 4×1 微内核并行直接写回行优先 `out`，零转置拷贝。
    pub fn matmul_quantized_into(
        &self,
        xq: &[i8],
        xs: &[f32],
        m: usize,
        bias: Option<&[f32]>,
        out: &mut [f32],
    ) {
        let cols = self.cols;
        let rows = self.rows;
        let blocks = cols / BLOCK;
        let dot1x1 = dot_q8_1x1_kernel();
        let dot4x1 = dot_q8_4x1_kernel();
        let dot1x4 = dot_q8_1x4_kernel();
        let dot4x4 = dot_q8_4x4_kernel();

        // 按当前线程池线程数切块并对齐到 4 的倍数（最大化 4×4 / 4×1 微内核覆盖、减少任务拆分波次）；
        // 极小矩阵直接单线程执行，避免 Windows 线程池唤醒开销超过计算本身。
        let n_threads = rayon::current_num_threads().max(1);
        let serial = n_threads <= 1 || rows * cols * m < 1_048_576;
        let rows_per_task = (rows.div_ceil(n_threads).clamp(32, 512) + 3) & !3;

        if m == 1 {
            let run_m1 = |row_start: usize, dst_chunk: &mut [f32]| {
                let len = dst_chunk.len();
                let mut r = 0;
                while r + 4 <= len {
                    let row = row_start + r;
                    let ws = [
                        &self.weights[row * cols..(row + 1) * cols],
                        &self.weights[(row + 1) * cols..(row + 2) * cols],
                        &self.weights[(row + 2) * cols..(row + 3) * cols],
                        &self.weights[(row + 3) * cols..(row + 4) * cols],
                    ];
                    let sc = [
                        &self.scales[row * blocks..(row + 1) * blocks],
                        &self.scales[(row + 1) * blocks..(row + 2) * blocks],
                        &self.scales[(row + 2) * blocks..(row + 3) * blocks],
                        &self.scales[(row + 3) * blocks..(row + 4) * blocks],
                    ];
                    let vals = dot4x1(ws, sc, xq, xs);
                    if let Some(b) = bias {
                        dst_chunk[r] = vals[0] + b[row];
                        dst_chunk[r + 1] = vals[1] + b[row + 1];
                        dst_chunk[r + 2] = vals[2] + b[row + 2];
                        dst_chunk[r + 3] = vals[3] + b[row + 3];
                    } else {
                        dst_chunk[r..r + 4].copy_from_slice(&vals);
                    }
                    r += 4;
                }
                while r < len {
                    let row = row_start + r;
                    let w_row = &self.weights[row * cols..(row + 1) * cols];
                    let ws_row = &self.scales[row * blocks..(row + 1) * blocks];
                    let mut v = dot1x1(w_row, ws_row, xq, xs);
                    if let Some(b) = bias {
                        v += b[row];
                    }
                    dst_chunk[r] = v;
                    r += 1;
                }
            };
            if serial {
                run_m1(0, out);
            } else {
                out.par_chunks_mut(rows_per_task)
                    .enumerate()
                    .for_each(|(task, dst_chunk)| run_m1(task * rows_per_task, dst_chunk));
            }
            return;
        }

        let out_ptr = SendMutPtr(out.as_mut_ptr());
        let run_range = |row_start: usize, row_end: usize| {
            let mut row = row_start;
            while row + 4 <= row_end {
                let ws = [
                    &self.weights[row * cols..(row + 1) * cols],
                    &self.weights[(row + 1) * cols..(row + 2) * cols],
                    &self.weights[(row + 2) * cols..(row + 3) * cols],
                    &self.weights[(row + 3) * cols..(row + 4) * cols],
                ];
                let sc = [
                    &self.scales[row * blocks..(row + 1) * blocks],
                    &self.scales[(row + 1) * blocks..(row + 2) * blocks],
                    &self.scales[(row + 2) * blocks..(row + 3) * blocks],
                    &self.scales[(row + 3) * blocks..(row + 4) * blocks],
                ];
                let b0 = bias.map_or(0.0, |b| b[row]);
                let b1 = bias.map_or(0.0, |b| b[row + 1]);
                let b2 = bias.map_or(0.0, |b| b[row + 2]);
                let b3 = bias.map_or(0.0, |b| b[row + 3]);

                let mut i = 0;
                while i + 4 <= m {
                    let xs_q = [
                        &xq[i * cols..(i + 1) * cols],
                        &xq[(i + 1) * cols..(i + 2) * cols],
                        &xq[(i + 2) * cols..(i + 3) * cols],
                        &xq[(i + 3) * cols..(i + 4) * cols],
                    ];
                    let xs_s = [
                        &xs[i * blocks..(i + 1) * blocks],
                        &xs[(i + 1) * blocks..(i + 2) * blocks],
                        &xs[(i + 2) * blocks..(i + 3) * blocks],
                        &xs[(i + 3) * blocks..(i + 4) * blocks],
                    ];
                    // tile[w_idx][x_idx]
                    let tile = dot4x4(ws, sc, xs_q, xs_s);
                    let biases = [b0, b1, b2, b3];
                    // SAFETY: 每个 task 拥有独享的 [row_start..row_end] 列，互不重叠
                    unsafe {
                        for (wi, (vals, bias)) in tile.iter().zip(biases).enumerate() {
                            for (xi, &val) in vals.iter().enumerate() {
                                out_ptr.write((i + xi) * rows + row + wi, val + bias);
                            }
                        }
                    }
                    i += 4;
                }
                while i < m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let xs_row = &xs[i * blocks..(i + 1) * blocks];
                    let vals = dot4x1(ws, sc, x_row, xs_row);
                    let base = i * rows + row;
                    // SAFETY: 同上
                    unsafe {
                        out_ptr.write(base, vals[0] + b0);
                        out_ptr.write(base + 1, vals[1] + b1);
                        out_ptr.write(base + 2, vals[2] + b2);
                        out_ptr.write(base + 3, vals[3] + b3);
                    }
                    i += 1;
                }
                row += 4;
            }
            while row < row_end {
                let w_row = &self.weights[row * cols..(row + 1) * cols];
                let ws_row = &self.scales[row * blocks..(row + 1) * blocks];
                let b_val = bias.map_or(0.0, |b| b[row]);
                let mut i = 0;
                while i + 4 <= m {
                    let xs_q = [
                        &xq[i * cols..(i + 1) * cols],
                        &xq[(i + 1) * cols..(i + 2) * cols],
                        &xq[(i + 2) * cols..(i + 3) * cols],
                        &xq[(i + 3) * cols..(i + 4) * cols],
                    ];
                    let xs_s = [
                        &xs[i * blocks..(i + 1) * blocks],
                        &xs[(i + 1) * blocks..(i + 2) * blocks],
                        &xs[(i + 2) * blocks..(i + 3) * blocks],
                        &xs[(i + 3) * blocks..(i + 4) * blocks],
                    ];
                    let vals = dot1x4(w_row, ws_row, xs_q, xs_s);
                    // SAFETY: 同上
                    unsafe {
                        out_ptr.write(i * rows + row, vals[0] + b_val);
                        out_ptr.write((i + 1) * rows + row, vals[1] + b_val);
                        out_ptr.write((i + 2) * rows + row, vals[2] + b_val);
                        out_ptr.write((i + 3) * rows + row, vals[3] + b_val);
                    }
                    i += 4;
                }
                while i < m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let xs_row = &xs[i * blocks..(i + 1) * blocks];
                    let v = dot1x1(w_row, ws_row, x_row, xs_row) + b_val;
                    // SAFETY: 同上
                    unsafe {
                        out_ptr.write(i * rows + row, v);
                    }
                    i += 1;
                }
                row += 1;
            }
        };
        if serial {
            run_range(0, rows);
        } else {
            let n_tasks = rows.div_ceil(rows_per_task);
            (0..n_tasks).into_par_iter().for_each(|task| {
                let row_start = task * rows_per_task;
                let row_end = (row_start + rows_per_task).min(rows);
                run_range(row_start, row_end);
            });
        }
    }
}

/// 将长度为 `BLOCK` 倍数的 f32 切片量化为 Q8_0（每 32 个一块，值域 `[-127, 127]`），复用输出缓冲。
pub(crate) fn quantize_rows_into(values: &[f32], quantized: &mut Vec<i8>, scales: &mut Vec<f32>) {
    #[cfg(target_arch = "x86_64")]
    if Q8Matrix::supported() {
        avx2::quantize_rows_checked(values, quantized, scales);
        return;
    }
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

#[cfg(target_arch = "x86_64")]
fn supports_avx512_vnni() -> bool {
    is_x86_feature_detected!("avx512f")
        && is_x86_feature_detected!("avx512bw")
        && is_x86_feature_detected!("avx512dq")
        && is_x86_feature_detected!("avx512vl")
        && is_x86_feature_detected!("avx512vnni")
}

type Dequantize = fn(&[i8], &[f32], &mut [f32]);
type DotQ8x1x1 = fn(&[i8], &[f32], &[i8], &[f32]) -> f32;
type DotQ8x4x1 = fn([&[i8]; 4], [&[f32]; 4], &[i8], &[f32]) -> [f32; 4];
type DotQ8x1x4 = fn(&[i8], &[f32], [&[i8]; 4], [&[f32]; 4]) -> [f32; 4];
type DotQ8x4x4 = fn([&[i8]; 4], [&[f32]; 4], [&[i8]; 4], [&[f32]; 4]) -> [[f32; 4]; 4];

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

fn dot_q8_1x1_kernel() -> DotQ8x1x1 {
    #[cfg(target_arch = "x86_64")]
    {
        if supports_avx512_vnni() {
            return avx512vnni::dot_q8_checked;
        }
        if Q8Matrix::supported() {
            return avx2::dot_q8_checked;
        }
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

fn dot_q8_4x1_kernel() -> DotQ8x4x1 {
    #[cfg(target_arch = "x86_64")]
    {
        if supports_avx512_vnni() {
            return avx512vnni::dot_q8_4x1_checked;
        }
        if Q8Matrix::supported() {
            return avx2::dot_q8_4x1_checked;
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("dotprod") {
            return neon::dot_q8_4x1_dotprod_checked;
        }
        neon::dot_q8_4x1_neon
    }
    #[cfg(not(target_arch = "aarch64"))]
    scalar_dot_q8_4x1
}

fn dot_q8_1x4_kernel() -> DotQ8x1x4 {
    #[cfg(target_arch = "x86_64")]
    {
        if supports_avx512_vnni() {
            return avx512vnni::dot_q8_1x4_checked;
        }
        if Q8Matrix::supported() {
            return avx2::dot_q8_1x4_checked;
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("dotprod") {
            return neon::dot_q8_1x4_dotprod_checked;
        }
        neon::dot_q8_1x4_neon
    }
    #[cfg(not(target_arch = "aarch64"))]
    scalar_dot_q8_1x4
}

fn dot_q8_4x4_kernel() -> DotQ8x4x4 {
    #[cfg(target_arch = "x86_64")]
    {
        if supports_avx512_vnni() {
            return avx512vnni::dot_q8_4x4_checked;
        }
        if Q8Matrix::supported() {
            return avx2::dot_q8_4x4_checked;
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        if std::arch::is_aarch64_feature_detected!("dotprod") {
            return neon::dot_q8_4x4_dotprod_checked;
        }
        neon::dot_q8_4x4_neon
    }
    #[cfg(not(target_arch = "aarch64"))]
    scalar_dot_q8_4x4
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
fn scalar_dot_q8_4x1(w: [&[i8]; 4], ws: [&[f32]; 4], x: &[i8], xs: &[f32]) -> [f32; 4] {
    [
        scalar_dot_q8(w[0], ws[0], x, xs),
        scalar_dot_q8(w[1], ws[1], x, xs),
        scalar_dot_q8(w[2], ws[2], x, xs),
        scalar_dot_q8(w[3], ws[3], x, xs),
    ]
}

#[cfg(not(target_arch = "aarch64"))]
fn scalar_dot_q8_1x4(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
    [
        scalar_dot_q8(w, ws, x[0], xs[0]),
        scalar_dot_q8(w, ws, x[1], xs[1]),
        scalar_dot_q8(w, ws, x[2], xs[2]),
        scalar_dot_q8(w, ws, x[3], xs[3]),
    ]
}

#[cfg(not(target_arch = "aarch64"))]
fn scalar_dot_q8_4x4(
    w: [&[i8]; 4],
    ws: [&[f32]; 4],
    x: [&[i8]; 4],
    xs: [&[f32]; 4],
) -> [[f32; 4]; 4] {
    [
        scalar_dot_q8_1x4(w[0], ws[0], x, xs),
        scalar_dot_q8_1x4(w[1], ws[1], x, xs),
        scalar_dot_q8_1x4(w[2], ws[2], x, xs),
        scalar_dot_q8_1x4(w[3], ws[3], x, xs),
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

    pub(super) fn dot_q8_dotprod_checked(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        // SAFETY: 调用方已运行时检测 dotprod。
        unsafe { dot_q8_dotprod(w, ws, x, xs) }
    }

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
            // SAFETY: at3 + BLOCK <= w.len() == x.len()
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

    /// 4×1 微内核：1 行激活载入一次，同时点积 4 行权重（用于 `m == 1` 或 `m` 尾巴）。
    pub(super) fn dot_q8_4x1_dotprod_checked(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: &[i8],
        xs: &[f32],
    ) -> [f32; 4] {
        // SAFETY: 同上
        unsafe { dot_q8_1x4_dotprod(x, xs, w, ws) }
    }

    /// 1×4 微内核：1 行权重载入一次，同时点积 4 行激活。
    pub(super) fn dot_q8_1x4_dotprod_checked(
        w: &[i8],
        ws: &[f32],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [f32; 4] {
        // SAFETY: 同上
        unsafe { dot_q8_1x4_dotprod(w, ws, x, xs) }
    }

    #[target_feature(enable = "neon,dotprod")]
    unsafe fn dot_q8_1x4_dotprod(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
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

    /// 4×4 寄存器分块微内核：每块 4 行激活与 4 行权重各只从内存加载一次，完成 16 路 dotprod 并在 4 条 `float32x4_t` 寄存器累加。
    pub(super) fn dot_q8_4x4_dotprod_checked(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [[f32; 4]; 4] {
        // SAFETY: 调用方已运行时检测 dotprod。
        unsafe { dot_q8_4x4_dotprod(w, ws, x, xs) }
    }

    #[target_feature(enable = "neon,dotprod")]
    unsafe fn dot_q8_4x4_dotprod(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [[f32; 4]; 4] {
        let zero = vdupq_n_s32(0);
        let mut acc0 = vdupq_n_f32(0.0);
        let mut acc1 = vdupq_n_f32(0.0);
        let mut acc2 = vdupq_n_f32(0.0);
        let mut acc3 = vdupq_n_f32(0.0);
        for b in 0..ws[0].len() {
            let at = b * BLOCK;
            // SAFETY: at + BLOCK <= w[k].len() == x[j].len()
            unsafe {
                let x00 = vld1q_s8(x[0].as_ptr().add(at));
                let x01 = vld1q_s8(x[0].as_ptr().add(at + 16));
                let x10 = vld1q_s8(x[1].as_ptr().add(at));
                let x11 = vld1q_s8(x[1].as_ptr().add(at + 16));
                let x20 = vld1q_s8(x[2].as_ptr().add(at));
                let x21 = vld1q_s8(x[2].as_ptr().add(at + 16));
                let x30 = vld1q_s8(x[3].as_ptr().add(at));
                let x31 = vld1q_s8(x[3].as_ptr().add(at + 16));
                let xs_arr = [
                    *xs[0].get_unchecked(b),
                    *xs[1].get_unchecked(b),
                    *xs[2].get_unchecked(b),
                    *xs[3].get_unchecked(b),
                ];
                let xs_vec = vld1q_f32(xs_arr.as_ptr());

                // 权重行 0 × 4 激活行
                let w0 = vld1q_s8(w[0].as_ptr().add(at));
                let w1 = vld1q_s8(w[0].as_ptr().add(at + 16));
                let s0 = vpaddq_s32(
                    vpaddq_s32(
                        vdotq_s32(vdotq_s32(zero, w0, x00), w1, x01),
                        vdotq_s32(vdotq_s32(zero, w0, x10), w1, x11),
                    ),
                    vpaddq_s32(
                        vdotq_s32(vdotq_s32(zero, w0, x20), w1, x21),
                        vdotq_s32(vdotq_s32(zero, w0, x30), w1, x31),
                    ),
                );
                acc0 = vfmaq_f32(
                    acc0,
                    vcvtq_f32_s32(s0),
                    vmulq_f32(vdupq_n_f32(*ws[0].get_unchecked(b)), xs_vec),
                );

                // 权重行 1 × 4 激活行
                let w0 = vld1q_s8(w[1].as_ptr().add(at));
                let w1 = vld1q_s8(w[1].as_ptr().add(at + 16));
                let s1 = vpaddq_s32(
                    vpaddq_s32(
                        vdotq_s32(vdotq_s32(zero, w0, x00), w1, x01),
                        vdotq_s32(vdotq_s32(zero, w0, x10), w1, x11),
                    ),
                    vpaddq_s32(
                        vdotq_s32(vdotq_s32(zero, w0, x20), w1, x21),
                        vdotq_s32(vdotq_s32(zero, w0, x30), w1, x31),
                    ),
                );
                acc1 = vfmaq_f32(
                    acc1,
                    vcvtq_f32_s32(s1),
                    vmulq_f32(vdupq_n_f32(*ws[1].get_unchecked(b)), xs_vec),
                );

                // 权重行 2 × 4 激活行
                let w0 = vld1q_s8(w[2].as_ptr().add(at));
                let w1 = vld1q_s8(w[2].as_ptr().add(at + 16));
                let s2 = vpaddq_s32(
                    vpaddq_s32(
                        vdotq_s32(vdotq_s32(zero, w0, x00), w1, x01),
                        vdotq_s32(vdotq_s32(zero, w0, x10), w1, x11),
                    ),
                    vpaddq_s32(
                        vdotq_s32(vdotq_s32(zero, w0, x20), w1, x21),
                        vdotq_s32(vdotq_s32(zero, w0, x30), w1, x31),
                    ),
                );
                acc2 = vfmaq_f32(
                    acc2,
                    vcvtq_f32_s32(s2),
                    vmulq_f32(vdupq_n_f32(*ws[2].get_unchecked(b)), xs_vec),
                );

                // 权重行 3 × 4 激活行
                let w0 = vld1q_s8(w[3].as_ptr().add(at));
                let w1 = vld1q_s8(w[3].as_ptr().add(at + 16));
                let s3 = vpaddq_s32(
                    vpaddq_s32(
                        vdotq_s32(vdotq_s32(zero, w0, x00), w1, x01),
                        vdotq_s32(vdotq_s32(zero, w0, x10), w1, x11),
                    ),
                    vpaddq_s32(
                        vdotq_s32(vdotq_s32(zero, w0, x20), w1, x21),
                        vdotq_s32(vdotq_s32(zero, w0, x30), w1, x31),
                    ),
                );
                acc3 = vfmaq_f32(
                    acc3,
                    vcvtq_f32_s32(s3),
                    vmulq_f32(vdupq_n_f32(*ws[3].get_unchecked(b)), xs_vec),
                );
            }
        }
        let mut out = [[0.0f32; 4]; 4];
        // SAFETY: 每行恰好 4 个 f32
        unsafe {
            vst1q_f32(out[0].as_mut_ptr(), acc0);
            vst1q_f32(out[1].as_mut_ptr(), acc1);
            vst1q_f32(out[2].as_mut_ptr(), acc2);
            vst1q_f32(out[3].as_mut_ptr(), acc3);
        }
        out
    }

    pub(super) fn dot_q8_neon(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        // SAFETY: aarch64 标配 NEON。
        unsafe { dot_q8_neon_inner(w, ws, x, xs) }
    }

    pub(super) fn dot_q8_4x1_neon(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: &[i8],
        xs: &[f32],
    ) -> [f32; 4] {
        [
            dot_q8_neon(w[0], ws[0], x, xs),
            dot_q8_neon(w[1], ws[1], x, xs),
            dot_q8_neon(w[2], ws[2], x, xs),
            dot_q8_neon(w[3], ws[3], x, xs),
        ]
    }

    pub(super) fn dot_q8_1x4_neon(
        w: &[i8],
        ws: &[f32],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [f32; 4] {
        [
            dot_q8_neon(w, ws, x[0], xs[0]),
            dot_q8_neon(w, ws, x[1], xs[1]),
            dot_q8_neon(w, ws, x[2], xs[2]),
            dot_q8_neon(w, ws, x[3], xs[3]),
        ]
    }

    pub(super) fn dot_q8_4x4_neon(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [[f32; 4]; 4] {
        [
            dot_q8_1x4_neon(w[0], ws[0], x, xs),
            dot_q8_1x4_neon(w[1], ws[1], x, xs),
            dot_q8_1x4_neon(w[2], ws[2], x, xs),
            dot_q8_1x4_neon(w[3], ws[3], x, xs),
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
        __m256, _mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_loadl_epi64, _mm_max_ps, _mm_max_ss,
        _mm_movehl_ps, _mm_shuffle_ps, _mm256_andnot_ps, _mm256_castps256_ps128,
        _mm256_cvtepi8_epi32, _mm256_cvtepi32_ps, _mm256_cvtps_epi32, _mm256_extractf128_ps,
        _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_loadu_si256, _mm256_madd_epi16,
        _mm256_maddubs_epi16, _mm256_max_ps, _mm256_min_ps, _mm256_mul_ps, _mm256_packs_epi16,
        _mm256_packs_epi32, _mm256_permutevar8x32_epi32, _mm256_set1_epi16, _mm256_set1_ps,
        _mm256_setr_epi32, _mm256_setzero_ps, _mm256_sign_epi8, _mm256_storeu_ps,
        _mm256_storeu_si256,
    };

    use super::BLOCK;

    pub(super) fn quantize_rows_checked(
        values: &[f32],
        quantized: &mut Vec<i8>,
        scales: &mut Vec<f32>,
    ) {
        // SAFETY：已查过本机支持 AVX2 与 FMA
        unsafe { quantize_rows(values, quantized, scales) }
    }

    pub(super) fn dequantize_checked(w: &[i8], scales: &[f32], out: &mut [f32]) {
        // SAFETY：已查过本机支持 AVX2 与 FMA
        unsafe { dequantize(w, scales, out) }
    }

    pub(super) fn dot_q8_checked(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        // SAFETY：同上
        unsafe { dot_q8(w, ws, x, xs) }
    }

    pub(super) fn dot_q8_4x1_checked(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: &[i8],
        xs: &[f32],
    ) -> [f32; 4] {
        // SAFETY：同上
        unsafe { dot_q8_1x4(x, xs, w, ws) }
    }

    pub(super) fn dot_q8_1x4_checked(
        w: &[i8],
        ws: &[f32],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [f32; 4] {
        // SAFETY：同上
        unsafe { dot_q8_1x4(w, ws, x, xs) }
    }

    pub(super) fn dot_q8_4x4_checked(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [[f32; 4]; 4] {
        // SAFETY：同上
        unsafe {
            let [r0, r1] = dot_q8_2x4([w[0], w[1]], [ws[0], ws[1]], x, xs);
            let [r2, r3] = dot_q8_2x4([w[2], w[3]], [ws[2], ws[3]], x, xs);
            [r0, r1, r2, r3]
        }
    }

    /// AVX2 向量化 Q8_0 量化：每块 32 个 f32 直接用硬件 `vcvtps2dq + vpacks + vpermvar8x32` 打包为 32 个 `i8`，
    /// 彻底消除 Windows MSVC 默认 SSE2 下每元素调用 CRT `roundf()` 的巨大开销。
    #[target_feature(enable = "avx2,fma")]
    unsafe fn quantize_rows(values: &[f32], quantized: &mut Vec<i8>, scales: &mut Vec<f32>) {
        let n_blocks = values.len() / BLOCK;
        quantized.resize(n_blocks * BLOCK, 0);
        scales.resize(n_blocks, 0.0);
        let sign_mask = _mm256_set1_ps(-0.0);
        let min_q = _mm256_set1_ps(-127.0);
        let max_q = _mm256_set1_ps(127.0);
        let perm = _mm256_setr_epi32(0, 4, 1, 5, 2, 6, 3, 7);
        let vptr = values.as_ptr();
        let qptr = quantized.as_mut_ptr();
        for b in 0..n_blocks {
            let base = b * BLOCK;
            // SAFETY: base + 32 <= values.len() && base + 32 <= quantized.len()
            unsafe {
                let v0 = _mm256_loadu_ps(vptr.add(base));
                let v1 = _mm256_loadu_ps(vptr.add(base + 8));
                let v2 = _mm256_loadu_ps(vptr.add(base + 16));
                let v3 = _mm256_loadu_ps(vptr.add(base + 24));
                let m01 = _mm256_max_ps(
                    _mm256_andnot_ps(sign_mask, v0),
                    _mm256_andnot_ps(sign_mask, v1),
                );
                let m23 = _mm256_max_ps(
                    _mm256_andnot_ps(sign_mask, v2),
                    _mm256_andnot_ps(sign_mask, v3),
                );
                let max_v = horizontal_max(_mm256_max_ps(m01, m23));
                let scale = max_v / 127.0;
                *scales.get_unchecked_mut(b) = scale;
                let inv = if scale > 0.0 { 1.0 / scale } else { 0.0 };
                let vinv = _mm256_set1_ps(inv);
                let i0 = _mm256_cvtps_epi32(_mm256_min_ps(
                    _mm256_max_ps(_mm256_mul_ps(v0, vinv), min_q),
                    max_q,
                ));
                let i1 = _mm256_cvtps_epi32(_mm256_min_ps(
                    _mm256_max_ps(_mm256_mul_ps(v1, vinv), min_q),
                    max_q,
                ));
                let i2 = _mm256_cvtps_epi32(_mm256_min_ps(
                    _mm256_max_ps(_mm256_mul_ps(v2, vinv), min_q),
                    max_q,
                ));
                let i3 = _mm256_cvtps_epi32(_mm256_min_ps(
                    _mm256_max_ps(_mm256_mul_ps(v3, vinv), min_q),
                    max_q,
                ));
                let p01 = _mm256_packs_epi32(i0, i1);
                let p23 = _mm256_packs_epi32(i2, i3);
                let packed = _mm256_packs_epi16(p01, p23);
                let ordered = _mm256_permutevar8x32_epi32(packed, perm);
                _mm256_storeu_si256(qptr.add(base).cast(), ordered);
            }
        }
    }

    #[target_feature(enable = "avx2,fma")]
    unsafe fn dequantize(w: &[i8], scales: &[f32], out: &mut [f32]) {
        for (b, &scale) in scales.iter().enumerate() {
            let scale = _mm256_set1_ps(scale);
            for part in 0..4 {
                let at = b * BLOCK + part * 8;
                // SAFETY：`at + 8 <= w.len() == out.len()`
                unsafe {
                    let bytes = _mm_loadl_epi64(w.as_ptr().add(at).cast());
                    let values = _mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(bytes));
                    _mm256_storeu_ps(out.as_mut_ptr().add(at), _mm256_mul_ps(values, scale));
                }
            }
        }
    }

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

    #[target_feature(enable = "avx2,fma")]
    unsafe fn dot_q8_1x4(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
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

    /// 2 行权重 × 4 行激活的 AVX2 寄存器共享微内核（8 个累加器刚好不溢 16 YMM，激活加载减半）。
    #[target_feature(enable = "avx2,fma")]
    unsafe fn dot_q8_2x4(
        w: [&[i8]; 2],
        ws: [&[f32]; 2],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [[f32; 4]; 2] {
        let ones = _mm256_set1_epi16(1);
        let mut acc0 = [_mm256_setzero_ps(); 4];
        let mut acc1 = [_mm256_setzero_ps(); 4];
        let blocks = ws[0].len();
        for b in 0..blocks {
            let at = b * BLOCK;
            // SAFETY: at + 32 <= w[r].len() == x[k].len()
            unsafe {
                let wv0 = _mm256_loadu_si256(w[0].as_ptr().add(at).cast());
                let wv1 = _mm256_loadu_si256(w[1].as_ptr().add(at).cast());
                let aw0 = _mm256_sign_epi8(wv0, wv0);
                let aw1 = _mm256_sign_epi8(wv1, wv1);
                let ws0 = *ws[0].get_unchecked(b);
                let ws1 = *ws[1].get_unchecked(b);

                for k in 0..4 {
                    let xv = _mm256_loadu_si256(x[k].as_ptr().add(at).cast());
                    let xsk = *xs[k].get_unchecked(b);

                    let p0 = _mm256_madd_epi16(
                        _mm256_maddubs_epi16(aw0, _mm256_sign_epi8(xv, wv0)),
                        ones,
                    );
                    acc0[k] =
                        _mm256_fmadd_ps(_mm256_cvtepi32_ps(p0), _mm256_set1_ps(ws0 * xsk), acc0[k]);

                    let p1 = _mm256_madd_epi16(
                        _mm256_maddubs_epi16(aw1, _mm256_sign_epi8(xv, wv1)),
                        ones,
                    );
                    acc1[k] =
                        _mm256_fmadd_ps(_mm256_cvtepi32_ps(p1), _mm256_set1_ps(ws1 * xsk), acc1[k]);
                }
            }
        }
        [
            [
                horizontal_sum(acc0[0]),
                horizontal_sum(acc0[1]),
                horizontal_sum(acc0[2]),
                horizontal_sum(acc0[3]),
            ],
            [
                horizontal_sum(acc1[0]),
                horizontal_sum(acc1[1]),
                horizontal_sum(acc1[2]),
                horizontal_sum(acc1[3]),
            ],
        ]
    }

    #[target_feature(enable = "avx2,fma")]
    pub(super) fn horizontal_sum(v: __m256) -> f32 {
        let low = _mm256_castps256_ps128(v);
        let high = _mm256_extractf128_ps(v, 1);
        let quad = _mm_add_ps(low, high);
        let pair = _mm_add_ps(quad, _mm_movehl_ps(quad, quad));
        let single = _mm_add_ss(pair, _mm_shuffle_ps(pair, pair, 0b01));
        _mm_cvtss_f32(single)
    }

    #[target_feature(enable = "avx2,fma")]
    fn horizontal_max(v: __m256) -> f32 {
        let low = _mm256_castps256_ps128(v);
        let high = _mm256_extractf128_ps(v, 1);
        let quad = _mm_max_ps(low, high);
        let pair = _mm_max_ps(quad, _mm_movehl_ps(quad, quad));
        let single = _mm_max_ss(pair, _mm_shuffle_ps(pair, pair, 0b01));
        _mm_cvtss_f32(single)
    }
}

/// 512-bit AVX-512 VNNI 微内核（Zen 4/5、Intel Ice Lake+ 等）：
/// - 单次迭代处理 2 个 Q8 块（64 字节），用 `vpdpbusd` 单指令完成 `u8×i8 → i32` 点积；
/// - 借助 32 个 ZMM 寄存器完整驻留 `4×4` 全部 16 个 512-bit 累加器，零寄存器溢出；
/// - 权重与激活均严格量化在 `[-127, 127]`，`0 - x` 永不溢出 `i8`。
#[cfg(target_arch = "x86_64")]
mod avx512vnni {
    use std::arch::x86_64::{
        __m512, _mm256_cvtepi32_ps, _mm256_dpbusd_epi32, _mm256_fmadd_ps, _mm256_loadu_si256,
        _mm256_set1_ps, _mm256_setzero_ps, _mm256_setzero_si256, _mm256_sign_epi8, _mm512_abs_epi8,
        _mm512_cvtepi32_ps, _mm512_dpbusd_epi32, _mm512_fmadd_ps, _mm512_insertf32x8,
        _mm512_loadu_si512, _mm512_mask_sub_epi8, _mm512_movepi8_mask, _mm512_reduce_add_ps,
        _mm512_set1_ps, _mm512_setzero_ps, _mm512_setzero_si512,
    };

    use super::BLOCK;
    use super::avx2::horizontal_sum;

    pub(super) fn dot_q8_checked(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        // SAFETY：调用方已检测 avx512f/bw/dq/vl/vnni
        unsafe { dot_q8(w, ws, x, xs) }
    }

    pub(super) fn dot_q8_4x1_checked(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: &[i8],
        xs: &[f32],
    ) -> [f32; 4] {
        // SAFETY：同上
        unsafe { dot_q8_1x4(x, xs, w, ws) }
    }

    pub(super) fn dot_q8_1x4_checked(
        w: &[i8],
        ws: &[f32],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [f32; 4] {
        // SAFETY：同上
        unsafe { dot_q8_1x4(w, ws, x, xs) }
    }

    pub(super) fn dot_q8_4x4_checked(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [[f32; 4]; 4] {
        // SAFETY：同上
        unsafe { dot_q8_4x4(w, ws, x, xs) }
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512dq,avx512vl,avx512vnni")]
    #[inline]
    fn scale_pair(lo: f32, hi: f32) -> __m512 {
        _mm512_insertf32x8::<1>(_mm512_set1_ps(lo), _mm256_set1_ps(hi))
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512dq,avx512vl,avx512vnni")]
    unsafe fn dot_q8(w: &[i8], ws: &[f32], x: &[i8], xs: &[f32]) -> f32 {
        let blocks = ws.len();
        let zero512 = _mm512_setzero_si512();
        let mut acc = _mm512_setzero_ps();
        let mut b = 0;
        while b + 2 <= blocks {
            let at = b * BLOCK;
            // SAFETY: at + 64 <= w.len() == x.len()
            unsafe {
                let wv = _mm512_loadu_si512(w.as_ptr().add(at).cast());
                let xv = _mm512_loadu_si512(x.as_ptr().add(at).cast());
                let aw = _mm512_abs_epi8(wv);
                let neg = _mm512_movepi8_mask(wv);
                let sx = _mm512_mask_sub_epi8(xv, neg, zero512, xv);
                let p32 = _mm512_dpbusd_epi32(zero512, aw, sx);
                let s = scale_pair(
                    *ws.get_unchecked(b) * *xs.get_unchecked(b),
                    *ws.get_unchecked(b + 1) * *xs.get_unchecked(b + 1),
                );
                acc = _mm512_fmadd_ps(_mm512_cvtepi32_ps(p32), s, acc);
            }
            b += 2;
        }
        let mut sum = _mm512_reduce_add_ps(acc);
        if b < blocks {
            let at = b * BLOCK;
            let zero256 = _mm256_setzero_si256();
            // SAFETY: at + 32 <= w.len() == x.len()
            unsafe {
                let wv = _mm256_loadu_si256(w.as_ptr().add(at).cast());
                let xv = _mm256_loadu_si256(x.as_ptr().add(at).cast());
                let p32 = _mm256_dpbusd_epi32(
                    zero256,
                    _mm256_sign_epi8(wv, wv),
                    _mm256_sign_epi8(xv, wv),
                );
                let s = _mm256_set1_ps(*ws.get_unchecked(b) * *xs.get_unchecked(b));
                sum += horizontal_sum(_mm256_fmadd_ps(
                    _mm256_cvtepi32_ps(p32),
                    s,
                    _mm256_setzero_ps(),
                ));
            }
        }
        sum
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512dq,avx512vl,avx512vnni")]
    unsafe fn dot_q8_1x4(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
        let blocks = ws.len();
        let zero512 = _mm512_setzero_si512();
        let mut acc = [_mm512_setzero_ps(); 4];
        let mut b = 0;
        while b + 2 <= blocks {
            let at = b * BLOCK;
            // SAFETY: at + 64 <= w.len() == x[k].len()
            unsafe {
                let wv = _mm512_loadu_si512(w.as_ptr().add(at).cast());
                let aw = _mm512_abs_epi8(wv);
                let neg = _mm512_movepi8_mask(wv);
                let ws_lo = *ws.get_unchecked(b);
                let ws_hi = *ws.get_unchecked(b + 1);
                for k in 0..4 {
                    let xv = _mm512_loadu_si512(x[k].as_ptr().add(at).cast());
                    let sx = _mm512_mask_sub_epi8(xv, neg, zero512, xv);
                    let p32 = _mm512_dpbusd_epi32(zero512, aw, sx);
                    let s = scale_pair(
                        ws_lo * *xs[k].get_unchecked(b),
                        ws_hi * *xs[k].get_unchecked(b + 1),
                    );
                    acc[k] = _mm512_fmadd_ps(_mm512_cvtepi32_ps(p32), s, acc[k]);
                }
            }
            b += 2;
        }
        let mut out = [
            _mm512_reduce_add_ps(acc[0]),
            _mm512_reduce_add_ps(acc[1]),
            _mm512_reduce_add_ps(acc[2]),
            _mm512_reduce_add_ps(acc[3]),
        ];
        if b < blocks {
            let at = b * BLOCK;
            let zero256 = _mm256_setzero_si256();
            // SAFETY: at + 32 <= w.len() == x[k].len()
            unsafe {
                let wv = _mm256_loadu_si256(w.as_ptr().add(at).cast());
                let aw = _mm256_sign_epi8(wv, wv);
                let w_s = *ws.get_unchecked(b);
                for k in 0..4 {
                    let xv = _mm256_loadu_si256(x[k].as_ptr().add(at).cast());
                    let p32 = _mm256_dpbusd_epi32(zero256, aw, _mm256_sign_epi8(xv, wv));
                    let s = _mm256_set1_ps(w_s * *xs[k].get_unchecked(b));
                    out[k] += horizontal_sum(_mm256_fmadd_ps(
                        _mm256_cvtepi32_ps(p32),
                        s,
                        _mm256_setzero_ps(),
                    ));
                }
            }
        }
        out
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512dq,avx512vl,avx512vnni")]
    unsafe fn dot_q8_4x4(
        w: [&[i8]; 4],
        ws: [&[f32]; 4],
        x: [&[i8]; 4],
        xs: [&[f32]; 4],
    ) -> [[f32; 4]; 4] {
        let blocks = ws[0].len();
        let zero512 = _mm512_setzero_si512();
        let mut acc = [[_mm512_setzero_ps(); 4]; 4];
        let mut b = 0;
        while b + 2 <= blocks {
            let at = b * BLOCK;
            // SAFETY: at + 64 <= w[r].len() == x[k].len()
            unsafe {
                let wv0 = _mm512_loadu_si512(w[0].as_ptr().add(at).cast());
                let wv1 = _mm512_loadu_si512(w[1].as_ptr().add(at).cast());
                let wv2 = _mm512_loadu_si512(w[2].as_ptr().add(at).cast());
                let wv3 = _mm512_loadu_si512(w[3].as_ptr().add(at).cast());

                let aw0 = _mm512_abs_epi8(wv0);
                let aw1 = _mm512_abs_epi8(wv1);
                let aw2 = _mm512_abs_epi8(wv2);
                let aw3 = _mm512_abs_epi8(wv3);

                let neg0 = _mm512_movepi8_mask(wv0);
                let neg1 = _mm512_movepi8_mask(wv1);
                let neg2 = _mm512_movepi8_mask(wv2);
                let neg3 = _mm512_movepi8_mask(wv3);

                let ws_lo = [
                    *ws[0].get_unchecked(b),
                    *ws[1].get_unchecked(b),
                    *ws[2].get_unchecked(b),
                    *ws[3].get_unchecked(b),
                ];
                let ws_hi = [
                    *ws[0].get_unchecked(b + 1),
                    *ws[1].get_unchecked(b + 1),
                    *ws[2].get_unchecked(b + 1),
                    *ws[3].get_unchecked(b + 1),
                ];

                for k in 0..4 {
                    let xv = _mm512_loadu_si512(x[k].as_ptr().add(at).cast());
                    let x_lo = *xs[k].get_unchecked(b);
                    let x_hi = *xs[k].get_unchecked(b + 1);

                    let p0 = _mm512_dpbusd_epi32(
                        zero512,
                        aw0,
                        _mm512_mask_sub_epi8(xv, neg0, zero512, xv),
                    );
                    acc[0][k] = _mm512_fmadd_ps(
                        _mm512_cvtepi32_ps(p0),
                        scale_pair(ws_lo[0] * x_lo, ws_hi[0] * x_hi),
                        acc[0][k],
                    );

                    let p1 = _mm512_dpbusd_epi32(
                        zero512,
                        aw1,
                        _mm512_mask_sub_epi8(xv, neg1, zero512, xv),
                    );
                    acc[1][k] = _mm512_fmadd_ps(
                        _mm512_cvtepi32_ps(p1),
                        scale_pair(ws_lo[1] * x_lo, ws_hi[1] * x_hi),
                        acc[1][k],
                    );

                    let p2 = _mm512_dpbusd_epi32(
                        zero512,
                        aw2,
                        _mm512_mask_sub_epi8(xv, neg2, zero512, xv),
                    );
                    acc[2][k] = _mm512_fmadd_ps(
                        _mm512_cvtepi32_ps(p2),
                        scale_pair(ws_lo[2] * x_lo, ws_hi[2] * x_hi),
                        acc[2][k],
                    );

                    let p3 = _mm512_dpbusd_epi32(
                        zero512,
                        aw3,
                        _mm512_mask_sub_epi8(xv, neg3, zero512, xv),
                    );
                    acc[3][k] = _mm512_fmadd_ps(
                        _mm512_cvtepi32_ps(p3),
                        scale_pair(ws_lo[3] * x_lo, ws_hi[3] * x_hi),
                        acc[3][k],
                    );
                }
            }
            b += 2;
        }
        let mut out = [[0.0f32; 4]; 4];
        for r in 0..4 {
            for k in 0..4 {
                out[r][k] = _mm512_reduce_add_ps(acc[r][k]);
            }
        }
        if b < blocks {
            let at = b * BLOCK;
            let zero256 = _mm256_setzero_si256();
            // SAFETY: at + 32 <= w[r].len() == x[k].len()
            unsafe {
                for r in 0..4 {
                    let wv = _mm256_loadu_si256(w[r].as_ptr().add(at).cast());
                    let aw = _mm256_sign_epi8(wv, wv);
                    let w_s = *ws[r].get_unchecked(b);
                    for k in 0..4 {
                        let xv = _mm256_loadu_si256(x[k].as_ptr().add(at).cast());
                        let p32 = _mm256_dpbusd_epi32(zero256, aw, _mm256_sign_epi8(xv, wv));
                        let s = _mm256_set1_ps(w_s * *xs[k].get_unchecked(b));
                        out[r][k] += horizontal_sum(_mm256_fmadd_ps(
                            _mm256_cvtepi32_ps(p32),
                            s,
                            _mm256_setzero_ps(),
                        ));
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{Q8Matrix, quantize_rows_into, scalar_dequantize, scalar_dot_q8};

    /// 量化后的乘积与 f32 相差在量化误差内；4×4 / 4×1 / 1×4 / 1×1 与偏置融合均与标量路径一致。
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

        // 覆盖偶数块（128 = 4 块，主路径 512-bit 2 块一步）与严格 [-127, 127] 范围
        let (rows2, cols2, m2) = (68, 128, 9);
        let w2: Vec<f32> = (0..rows2 * cols2)
            .map(|i| ((i * 23 % 97) as f32 - 48.0) / 30.0)
            .collect();
        let x2: Vec<f32> = (0..m2 * cols2)
            .map(|i| ((i * 19 % 41) as f32 - 20.0) / 12.0)
            .collect();
        let q2 = Q8Matrix::quantize(&w2, rows2, cols2).unwrap();
        assert!(q2.weights.iter().all(|&v| (-127..=127).contains(&v)));
        let got2 = q2.matmul(&x2, m2);
        let mut xq2 = Vec::new();
        let mut xs2 = Vec::new();
        quantize_rows_into(&x2, &mut xq2, &mut xs2);
        assert!(xq2.iter().all(|&v| (-127..=127).contains(&v)));
        let b2 = cols2 / 32;
        for i in 0..m2 {
            for j in 0..rows2 {
                let scalar = scalar_dot_q8(
                    &q2.weights[j * cols2..(j + 1) * cols2],
                    &q2.scales[j * b2..(j + 1) * b2],
                    &xq2[i * cols2..(i + 1) * cols2],
                    &xs2[i * b2..(i + 1) * b2],
                );
                let fast = got2[i * rows2 + j];
                assert!(
                    (fast - scalar).abs() < 1e-3,
                    "even-block mismatch {i},{j}: {fast} vs {scalar}"
                );
            }
        }

        // 验证 matmul_rows_into 行剪枝路径与全量 matmul 严格一致
        let subset: Vec<u32> = vec![0, 3, 7, 11, 15, 29, 44, 61, 67];
        let mut sub_out = vec![0.0f32; m2 * subset.len()];
        q2.matmul_rows_into(&x2, m2, &subset, &mut xq2, &mut xs2, &mut sub_out);
        for i in 0..m2 {
            for (k, &row) in subset.iter().enumerate() {
                let got_sub = sub_out[i * subset.len() + k];
                let got_full = got2[i * rows2 + row as usize];
                assert!(
                    (got_sub - got_full).abs() < 1e-4,
                    "subset mismatch {i},{row}: {got_sub} vs {got_full}"
                );
            }
        }
    }
}
