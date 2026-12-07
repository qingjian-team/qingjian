//! 按行对称 int8 量化的矩阵乘内核（与 ONNX Runtime `DynamicQuantizeLinear + MatMulInteger` 同口径）：
//! - 权重每输出行一个缩放 `w_scale[r]`，激活每行一个缩放 `x_scale[i]`；
//! - 内层 K 循环全程在 `i32` 累加器里跑，彻底消除分块 Q8_0 每 32 维一次的水平归约与浮点缩放开销；
//! - 运行时按 CPU 特性分发：
//!   - aarch64 `i8mm`（Apple M2+/ARMv8.6）：8×8 `smmla` 微内核（16 累加器、每 K+=8 步 1024 次 int8 乘加），
//!     只存一份预打包 2×8 权重（不保留冗余行优先副本，省下 25–40 MB 常驻内存）；
//!   - aarch64 `dotprod`（Apple M1/ARMv8.2+）：4×4 纯 `i32` `vdotq_s32`；
//!   - x86_64 `avx512vnni`：4×4 `_mm512_dpbusd_epi32`（末步减去 `128 * w_sum`）；
//!   - x86_64 `avx2`：4×4 `_mm256_maddubs_epi16` + `_mm256_madd_epi16`；
//!   - 其余平台：标量兜底。

use rayon::prelude::{
    IndexedParallelIterator, IntoParallelIterator, ParallelIterator, ParallelSliceMut,
};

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

/// 跨次调用复用的激活量化缓冲。
#[derive(Default)]
pub(super) struct QuantScratch {
    /// 逐行量化后的有符号 `i8`（`m × cols`）。
    pub xq: Vec<i8>,
    /// aarch64 `i8mm` 用：成对打包的 `2×8` 块（`m.div_ceil(2) × 2 * cols`）；
    /// x86_64 AVX-512 VNNI 用：偏置 +128 后的无符号 `u8`（`m × cols`）。
    pub x_aux: Vec<u8>,
    /// 每行缩放（长度 `m`）。
    pub xs: Vec<f32>,
}

/// 按行对称 int8 量化的权重矩阵（`rows × cols`，`cols` 为 32 的倍数）。
pub(super) struct Q8RowMatrix {
    rows: usize,
    cols: usize,
    /// 行优先 `rows × cols` 有符号 `i8`（`i8mm` 启用时为空，零冗余内存）。
    weights: Vec<i8>,
    /// aarch64 `i8mm` 预打包权重：每两行 `(2p, 2p+1)` 按 8 字节交错拼接（`rows.div_ceil(2) * 2 * cols`）。
    #[cfg(target_arch = "aarch64")]
    packed_i8mm: Vec<i8>,
    /// 每行权重缩放（`max(|w|) / 127.0`）。
    scales: Vec<f32>,
    /// 每行权重 `i8` 之和（供 AVX-512 VNNI 无符号偏置修正 `acc - 128 * w_sum`）。
    #[cfg(target_arch = "x86_64")]
    row_sums: Vec<i32>,
}

impl Q8RowMatrix {
    /// 逐行生成权重并直接量化为按行 int8（无整张 f32 临时分配，支持并行）。
    pub fn quantize_from_rows(
        rows: usize,
        cols: usize,
        fill_row: impl Fn(usize, &mut [f32]) + Sync,
    ) -> Option<Self> {
        if !cols.is_multiple_of(32) {
            return None;
        }
        let mut weights = vec![0i8; rows * cols];
        let mut scales = vec![0f32; rows];
        #[cfg(target_arch = "x86_64")]
        let mut row_sums = vec![0i32; rows];

        let quantize_one = |row_idx: usize, row_w: &mut [i8], buf: &mut [f32]| -> (f32, i32) {
            fill_row(row_idx, buf);
            let mut max = 0.0f32;
            for &v in buf.iter() {
                let a = v.abs();
                if a > max {
                    max = a;
                }
            }
            let scale = max / 127.0;
            let inv = if scale > 0.0 { 1.0 / scale } else { 0.0 };
            let mut sum = 0i32;
            for (dst, &v) in row_w.iter_mut().zip(buf.iter()) {
                let q = (v * inv).round().clamp(-127.0, 127.0) as i8;
                *dst = q;
                sum += i32::from(q);
            }
            (scale, sum)
        };

        if rows * cols >= 65_536 {
            #[cfg(target_arch = "x86_64")]
            {
                weights
                    .par_chunks_mut(cols)
                    .zip(scales.par_chunks_mut(1))
                    .zip(row_sums.par_chunks_mut(1))
                    .enumerate()
                    .for_each_init(
                        || vec![0f32; cols],
                        |buf, (r, ((rw, rs), rsum))| {
                            let (s, sum) = quantize_one(r, rw, buf);
                            rs[0] = s;
                            rsum[0] = sum;
                        },
                    );
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                weights
                    .par_chunks_mut(cols)
                    .zip(scales.par_chunks_mut(1))
                    .enumerate()
                    .for_each_init(
                        || vec![0f32; cols],
                        |buf, (r, (rw, rs))| {
                            let (s, _) = quantize_one(r, rw, buf);
                            rs[0] = s;
                        },
                    );
            }
        } else {
            let mut buf = vec![0f32; cols];
            for r in 0..rows {
                let (s, _sum) = quantize_one(r, &mut weights[r * cols..(r + 1) * cols], &mut buf);
                scales[r] = s;
                #[cfg(target_arch = "x86_64")]
                {
                    row_sums[r] = _sum;
                }
            }
        }

        #[cfg(target_arch = "aarch64")]
        let packed_i8mm = if supports_i8mm() {
            let packed = pack_pairs_2x8(&weights, rows, cols);
            // i8mm 路径全程只读 packed_i8mm，立即释放行优先副本省内存
            weights = Vec::new();
            packed
        } else {
            Vec::new()
        };

        Some(Self {
            rows,
            cols,
            weights,
            #[cfg(target_arch = "aarch64")]
            packed_i8mm,
            scales,
            #[cfg(target_arch = "x86_64")]
            row_sums,
        })
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    #[allow(dead_code)]
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// 零额外分配矩阵乘：`out[i, r] = dot(x[i], W[r]) + bias[r]`（行优先 `m × rows`）。
    pub fn matmul_into(
        &self,
        x: &[f32],
        m: usize,
        bias: Option<&[f32]>,
        scratch: &mut QuantScratch,
        out: &mut [f32],
    ) {
        debug_assert_eq!(x.len(), m * self.cols);
        debug_assert_eq!(out.len(), m * self.rows);
        if m == 0 {
            return;
        }
        quantize_activations(x, m, self.cols, scratch);

        let cols = self.cols;
        let rows = self.rows;
        let n_threads = rayon::current_num_threads().max(1);
        #[cfg(target_arch = "aarch64")]
        let serial_limit = 262_144usize;
        #[cfg(not(target_arch = "aarch64"))]
        let serial_limit = 524_288usize;
        let serial = n_threads <= 1 || rows * cols * m < serial_limit;

        #[cfg(target_arch = "aarch64")]
        {
            if supports_i8mm() {
                self.matmul_i8mm(m, bias, scratch, out, n_threads, serial);
                return;
            }
            if std::arch::is_aarch64_feature_detected!("dotprod") {
                self.matmul_dotprod(m, bias, scratch, out, n_threads, serial);
                return;
            }
        }

        #[cfg(target_arch = "x86_64")]
        {
            if supports_avx512_vnni() {
                self.matmul_avx512_vnni(m, bias, scratch, out, n_threads, serial);
                return;
            }
            if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
                self.matmul_avx2(m, bias, scratch, out, n_threads, serial);
                return;
            }
        }

        self.matmul_scalar(m, bias, scratch, out, n_threads, serial);
    }

    fn matmul_scalar(
        &self,
        m: usize,
        bias: Option<&[f32]>,
        scratch: &QuantScratch,
        out: &mut [f32],
        n_threads: usize,
        serial: bool,
    ) {
        let cols = self.cols;
        let rows = self.rows;
        let xq = &scratch.xq;
        let xs = &scratch.xs;
        let out_ptr = SendMutPtr(out.as_mut_ptr());
        let rows_per_task = (rows.div_ceil(n_threads).max(16) + 7) & !7;

        let run_range = |row_start: usize, row_end: usize| {
            for r in row_start..row_end {
                let w_row = &self.weights[r * cols..(r + 1) * cols];
                let ws = self.scales[r];
                let b = bias.map_or(0.0, |b| b[r]);
                for i in 0..m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let mut acc = 0i32;
                    for k in 0..cols {
                        acc += i32::from(w_row[k]) * i32::from(x_row[k]);
                    }
                    // SAFETY: 各任务负责互不重叠的列区间 [row_start..row_end]
                    unsafe { out_ptr.write(i * rows + r, acc as f32 * ws * xs[i] + b) };
                }
            }
        };

        if serial {
            run_range(0, rows);
        } else {
            let n_tasks = rows.div_ceil(rows_per_task);
            (0..n_tasks).into_par_iter().for_each(|task| {
                let start = task * rows_per_task;
                let end = (start + rows_per_task).min(rows);
                run_range(start, end);
            });
        }
    }
}

#[cfg(target_arch = "aarch64")]
#[inline]
fn supports_i8mm() -> bool {
    std::arch::is_aarch64_feature_detected!("i8mm")
}

#[cfg(target_arch = "x86_64")]
#[inline]
fn supports_avx512_vnni() -> bool {
    is_x86_feature_detected!("avx512f")
        && is_x86_feature_detected!("avx512bw")
        && is_x86_feature_detected!("avx512dq")
        && is_x86_feature_detected!("avx512vl")
        && is_x86_feature_detected!("avx512vnni")
}

/// 把 `rows × cols` 行优先 `i8` 按每两行 `(2p, 2p+1)`、每 8 字节一块交错打包，
/// 供 ARMv8.6 `smmla` 单次 `vld1q_s8` 直接载入 2×8 瓦片；奇数行末尾补零。
#[cfg(target_arch = "aarch64")]
fn pack_pairs_2x8(src: &[i8], rows: usize, cols: usize) -> Vec<i8> {
    let pairs = rows.div_ceil(2);
    let mut dst = vec![0i8; pairs * 2 * cols];
    let chunks = cols / 8;
    let pack_pair = |p: usize, dst_pair: &mut [i8]| {
        let r0 = p * 2;
        let r1 = r0 + 1;
        let row0 = &src[r0 * cols..(r0 + 1) * cols];
        let row1 = (r1 < rows).then(|| &src[r1 * cols..(r1 + 1) * cols]);
        for c in 0..chunks {
            let src_off = c * 8;
            let dst_off = c * 16;
            dst_pair[dst_off..dst_off + 8].copy_from_slice(&row0[src_off..src_off + 8]);
            if let Some(r1_slice) = row1 {
                dst_pair[dst_off + 8..dst_off + 16]
                    .copy_from_slice(&r1_slice[src_off..src_off + 8]);
            }
        }
    };
    if pairs * cols >= 65_536 {
        dst.par_chunks_mut(2 * cols)
            .enumerate()
            .for_each(|(p, dst_pair)| pack_pair(p, dst_pair));
    } else {
        for (p, dst_pair) in dst.chunks_mut(2 * cols).enumerate() {
            pack_pair(p, dst_pair);
        }
    }
    dst
}

/// 逐行量化 f32 激活为对称 int8，并按当前架构准备辅助打包缓冲。
fn quantize_activations(x: &[f32], m: usize, cols: usize, scratch: &mut QuantScratch) {
    scratch.xq.resize(m * cols, 0);
    scratch.xs.resize(m, 0.0);

    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: aarch64 必带 NEON
        unsafe {
            aarch64_kernels::quantize_rows_neon(x, m, cols, &mut scratch.xq, &mut scratch.xs)
        };
        if supports_i8mm() {
            let pairs = m.div_ceil(2);
            scratch.x_aux.resize(pairs * 2 * cols, 0);
            // SAFETY: i8 与 u8 内存布局一致，直接打包成 2×8 块（奇数行末尾补零）
            let dst_i8 = unsafe {
                std::slice::from_raw_parts_mut(
                    scratch.x_aux.as_mut_ptr() as *mut i8,
                    scratch.x_aux.len(),
                )
            };
            let chunks = cols / 8;
            for p in 0..pairs {
                let i0 = 2 * p;
                let i1 = i0 + 1;
                let r0 = &scratch.xq[i0 * cols..(i0 + 1) * cols];
                let r1 = (i1 < m).then(|| &scratch.xq[i1 * cols..(i1 + 1) * cols]);
                let dst = &mut dst_i8[p * 2 * cols..(p + 1) * 2 * cols];
                for c in 0..chunks {
                    let so = c * 8;
                    let doff = c * 16;
                    dst[doff..doff + 8].copy_from_slice(&r0[so..so + 8]);
                    if let Some(r1s) = r1 {
                        dst[doff + 8..doff + 16].copy_from_slice(&r1s[so..so + 8]);
                    } else {
                        dst[doff + 8..doff + 16].fill(0);
                    }
                }
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            let need_u8 = supports_avx512_vnni();
            if need_u8 {
                scratch.x_aux.resize(m * cols, 0);
            }
            // SAFETY: 已检测 AVX2 + FMA
            unsafe {
                x86_kernels::quantize_rows_avx2(
                    x,
                    m,
                    cols,
                    &mut scratch.xq,
                    if need_u8 {
                        Some(&mut scratch.x_aux)
                    } else {
                        None
                    },
                    &mut scratch.xs,
                );
            }
            return;
        }
    }

    #[cfg(not(target_arch = "aarch64"))]
    {
        for i in 0..m {
            let src = &x[i * cols..(i + 1) * cols];
            let dst = &mut scratch.xq[i * cols..(i + 1) * cols];
            let mut max = 0.0f32;
            for &v in src {
                let a = v.abs();
                if a > max {
                    max = a;
                }
            }
            let scale = max / 127.0;
            let inv = if scale > 0.0 { 1.0 / scale } else { 0.0 };
            scratch.xs[i] = scale;
            for (d, &v) in dst.iter_mut().zip(src.iter()) {
                *d = (v * inv).round().clamp(-127.0, 127.0) as i8;
            }
        }
    }
}

#[cfg(target_arch = "aarch64")]
mod aarch64_kernels;

#[cfg(target_arch = "x86_64")]
mod x86_kernels;

#[cfg(test)]
mod tests;
