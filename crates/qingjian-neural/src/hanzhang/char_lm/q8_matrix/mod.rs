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
mod neon;

#[cfg(target_arch = "x86_64")]
mod avx2;

/// 512-bit AVX-512 VNNI 微内核（Zen 4/5、Intel Ice Lake+ 等）：
/// - 单次迭代处理 2 个 Q8 块（64 字节），用 `vpdpbusd` 单指令完成 `u8×i8 → i32` 点积；
/// - 借助 32 个 ZMM 寄存器完整驻留 `4×4` 全部 16 个 512-bit 累加器，零寄存器溢出；
/// - 权重与激活均严格量化在 `[-127, 127]`，`0 - x` 永不溢出 `i8`。
#[cfg(target_arch = "x86_64")]
mod avx512vnni;

#[cfg(test)]
mod tests;
