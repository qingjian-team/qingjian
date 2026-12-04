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
impl Q8RowMatrix {
    fn matmul_i8mm(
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
        let x_pairs = m.div_ceil(2);
        let pair_stride = 2 * cols;
        // SAFETY: x_aux 与 packed_i8mm 按 2×8 打包，长度匹配 x_pairs * 2 * cols
        let x_packed = unsafe {
            std::slice::from_raw_parts(scratch.x_aux.as_ptr() as *const i8, scratch.x_aux.len())
        };
        let xs = &scratch.xs;
        let out_ptr = SendMutPtr(out.as_mut_ptr());
        // 按线程数均分并对齐到 8 的倍数（最大化 8×8 微内核覆盖、彻底消除尾部空闲波次）
        let rows_per_task = (rows.div_ceil(n_threads).max(16) + 7) & !7;

        let run_range = |row_start: usize, row_end: usize| {
            let mut r = row_start;
            while r + 8 <= row_end {
                let p0 = r / 2;
                let wps = [
                    &self.packed_i8mm[p0 * pair_stride..(p0 + 1) * pair_stride],
                    &self.packed_i8mm[(p0 + 1) * pair_stride..(p0 + 2) * pair_stride],
                    &self.packed_i8mm[(p0 + 2) * pair_stride..(p0 + 3) * pair_stride],
                    &self.packed_i8mm[(p0 + 3) * pair_stride..(p0 + 4) * pair_stride],
                ];
                let ws = &self.scales[r..r + 8];
                let bs: [f32; 8] = match bias {
                    Some(b) => b[r..r + 8].try_into().expect("8"),
                    None => [0.0; 8],
                };

                let mut xp = 0usize;
                while xp + 4 <= x_pairs {
                    let xps = [
                        &x_packed[xp * pair_stride..(xp + 1) * pair_stride],
                        &x_packed[(xp + 1) * pair_stride..(xp + 2) * pair_stride],
                        &x_packed[(xp + 2) * pair_stride..(xp + 3) * pair_stride],
                        &x_packed[(xp + 3) * pair_stride..(xp + 4) * pair_stride],
                    ];
                    // SAFETY: 已检测 i8mm 且 cols 为 32 的倍数
                    let tile = unsafe { aarch64_kernels::tile_8x8_i8mm(wps, xps, cols) };
                    let i0 = xp * 2;
                    let i_lim = (i0 + 8).min(m);
                    // SAFETY: 独享 [row_start..row_end] 列区间
                    unsafe {
                        for xi in 0..(i_lim - i0) {
                            let xsc = xs[i0 + xi];
                            let row_off = (i0 + xi) * rows + r;
                            for wr in 0..8 {
                                out_ptr.write(
                                    row_off + wr,
                                    tile[wr][xi] as f32 * ws[wr] * xsc + bs[wr],
                                );
                            }
                        }
                    }
                    xp += 4;
                }
                while xp + 2 <= x_pairs {
                    let xps = [
                        &x_packed[xp * pair_stride..(xp + 1) * pair_stride],
                        &x_packed[(xp + 1) * pair_stride..(xp + 2) * pair_stride],
                    ];
                    let tile = unsafe { aarch64_kernels::tile_8x4_i8mm(wps, xps, cols) };
                    let i0 = xp * 2;
                    let i_lim = (i0 + 4).min(m);
                    unsafe {
                        for xi in 0..(i_lim - i0) {
                            let xsc = xs[i0 + xi];
                            let row_off = (i0 + xi) * rows + r;
                            for wr in 0..8 {
                                out_ptr.write(
                                    row_off + wr,
                                    tile[wr][xi] as f32 * ws[wr] * xsc + bs[wr],
                                );
                            }
                        }
                    }
                    xp += 2;
                }
                if xp < x_pairs {
                    let xp0 = &x_packed[xp * pair_stride..(xp + 1) * pair_stride];
                    let tile = unsafe { aarch64_kernels::tile_8x2_i8mm(wps, xp0, cols) };
                    let i0 = xp * 2;
                    let i_lim = (i0 + 2).min(m);
                    unsafe {
                        for xi in 0..(i_lim - i0) {
                            let xsc = xs[i0 + xi];
                            let row_off = (i0 + xi) * rows + r;
                            for wr in 0..8 {
                                out_ptr.write(
                                    row_off + wr,
                                    tile[wr][xi] as f32 * ws[wr] * xsc + bs[wr],
                                );
                            }
                        }
                    }
                }
                r += 8;
            }
            while r < row_end {
                let p0 = r / 2;
                let wp0 = &self.packed_i8mm[p0 * pair_stride..(p0 + 1) * pair_stride];
                let r_lim = (r + 2).min(row_end);
                let mut xp = 0usize;
                while xp < x_pairs {
                    let xp0 = &x_packed[xp * pair_stride..(xp + 1) * pair_stride];
                    let tile = unsafe { aarch64_kernels::tile_2x2_i8mm(wp0, xp0, cols) };
                    let i0 = xp * 2;
                    let i_lim = (i0 + 2).min(m);
                    unsafe {
                        for xi in 0..(i_lim - i0) {
                            let xsc = xs[i0 + xi];
                            for (wr, tile_row) in tile.iter().enumerate().take(r_lim - r) {
                                let rr = r + wr;
                                let b_val = bias.map_or(0.0, |b| b[rr]);
                                out_ptr.write(
                                    (i0 + xi) * rows + rr,
                                    tile_row[xi] as f32 * self.scales[rr] * xsc + b_val,
                                );
                            }
                        }
                    }
                    xp += 1;
                }
                r += 2;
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

    fn matmul_dotprod(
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
            let mut r = row_start;
            while r + 4 <= row_end {
                let w_rows = [
                    &self.weights[r * cols..(r + 1) * cols],
                    &self.weights[(r + 1) * cols..(r + 2) * cols],
                    &self.weights[(r + 2) * cols..(r + 3) * cols],
                    &self.weights[(r + 3) * cols..(r + 4) * cols],
                ];
                let ws = [
                    self.scales[r],
                    self.scales[r + 1],
                    self.scales[r + 2],
                    self.scales[r + 3],
                ];
                let bs = match bias {
                    Some(b) => [b[r], b[r + 1], b[r + 2], b[r + 3]],
                    None => [0.0; 4],
                };
                let mut i = 0;
                while i + 4 <= m {
                    let x_rows = [
                        &xq[i * cols..(i + 1) * cols],
                        &xq[(i + 1) * cols..(i + 2) * cols],
                        &xq[(i + 2) * cols..(i + 3) * cols],
                        &xq[(i + 3) * cols..(i + 4) * cols],
                    ];
                    let tile = unsafe { aarch64_kernels::tile_4x4_dotprod(w_rows, x_rows, cols) };
                    unsafe {
                        for wr in 0..4 {
                            for xi in 0..4 {
                                let v = tile[wr][xi] as f32 * ws[wr] * xs[i + xi] + bs[wr];
                                out_ptr.write((i + xi) * rows + r + wr, v);
                            }
                        }
                    }
                    i += 4;
                }
                while i < m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let acc = unsafe { aarch64_kernels::dot_4x1_dotprod(w_rows, x_row, cols) };
                    unsafe {
                        for wr in 0..4 {
                            out_ptr
                                .write(i * rows + r + wr, acc[wr] as f32 * ws[wr] * xs[i] + bs[wr]);
                        }
                    }
                    i += 1;
                }
                r += 4;
            }
            while r < row_end {
                let w_row = &self.weights[r * cols..(r + 1) * cols];
                let w_scale = self.scales[r];
                let b_val = bias.map_or(0.0, |b| b[r]);
                for i in 0..m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let acc = unsafe { aarch64_kernels::dot_1x1_dotprod(w_row, x_row, cols) };
                    unsafe { out_ptr.write(i * rows + r, acc as f32 * w_scale * xs[i] + b_val) };
                }
                r += 1;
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

#[cfg(target_arch = "x86_64")]
impl Q8RowMatrix {
    fn matmul_avx512_vnni(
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
        let xu = &scratch.x_aux;
        let xs = &scratch.xs;
        let out_ptr = SendMutPtr(out.as_mut_ptr());
        let rows_per_task = (rows.div_ceil(n_threads).max(16) + 7) & !7;

        let run_range = |row_start: usize, row_end: usize| {
            let mut r = row_start;
            while r + 4 <= row_end {
                let w_rows = [
                    &self.weights[r * cols..(r + 1) * cols],
                    &self.weights[(r + 1) * cols..(r + 2) * cols],
                    &self.weights[(r + 2) * cols..(r + 3) * cols],
                    &self.weights[(r + 3) * cols..(r + 4) * cols],
                ];
                let ws = [
                    self.scales[r],
                    self.scales[r + 1],
                    self.scales[r + 2],
                    self.scales[r + 3],
                ];
                let corr = [
                    128 * self.row_sums[r],
                    128 * self.row_sums[r + 1],
                    128 * self.row_sums[r + 2],
                    128 * self.row_sums[r + 3],
                ];
                let bs = match bias {
                    Some(b) => [b[r], b[r + 1], b[r + 2], b[r + 3]],
                    None => [0.0; 4],
                };
                let mut i = 0;
                while i + 4 <= m {
                    let x_rows = [
                        &xu[i * cols..(i + 1) * cols],
                        &xu[(i + 1) * cols..(i + 2) * cols],
                        &xu[(i + 2) * cols..(i + 3) * cols],
                        &xu[(i + 3) * cols..(i + 4) * cols],
                    ];
                    let tile = unsafe { x86_kernels::tile_4x4_vnni(w_rows, x_rows, cols) };
                    unsafe {
                        for wr in 0..4 {
                            for xi in 0..4 {
                                let dot = tile[wr][xi] - corr[wr];
                                let v = dot as f32 * ws[wr] * xs[i + xi] + bs[wr];
                                out_ptr.write((i + xi) * rows + r + wr, v);
                            }
                        }
                    }
                    i += 4;
                }
                while i < m {
                    let x_row = &xu[i * cols..(i + 1) * cols];
                    let acc = unsafe { x86_kernels::dot_4x1_vnni(w_rows, x_row, cols) };
                    unsafe {
                        for wr in 0..4 {
                            let dot = acc[wr] - corr[wr];
                            out_ptr.write(i * rows + r + wr, dot as f32 * ws[wr] * xs[i] + bs[wr]);
                        }
                    }
                    i += 1;
                }
                r += 4;
            }
            while r < row_end {
                let w_row = &self.weights[r * cols..(r + 1) * cols];
                let w_scale = self.scales[r];
                let corr = 128 * self.row_sums[r];
                let b_val = bias.map_or(0.0, |b| b[r]);
                for i in 0..m {
                    let x_row = &xu[i * cols..(i + 1) * cols];
                    let acc = unsafe { x86_kernels::dot_1x1_vnni(w_row, x_row, cols) };
                    unsafe {
                        out_ptr.write(i * rows + r, (acc - corr) as f32 * w_scale * xs[i] + b_val);
                    }
                }
                r += 1;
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

    fn matmul_avx2(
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
            let mut r = row_start;
            while r + 4 <= row_end {
                let w_rows = [
                    &self.weights[r * cols..(r + 1) * cols],
                    &self.weights[(r + 1) * cols..(r + 2) * cols],
                    &self.weights[(r + 2) * cols..(r + 3) * cols],
                    &self.weights[(r + 3) * cols..(r + 4) * cols],
                ];
                let ws = [
                    self.scales[r],
                    self.scales[r + 1],
                    self.scales[r + 2],
                    self.scales[r + 3],
                ];
                let bs = match bias {
                    Some(b) => [b[r], b[r + 1], b[r + 2], b[r + 3]],
                    None => [0.0; 4],
                };
                let mut i = 0;
                while i + 4 <= m {
                    let x_rows = [
                        &xq[i * cols..(i + 1) * cols],
                        &xq[(i + 1) * cols..(i + 2) * cols],
                        &xq[(i + 2) * cols..(i + 3) * cols],
                        &xq[(i + 3) * cols..(i + 4) * cols],
                    ];
                    let tile = unsafe { x86_kernels::tile_4x4_avx2(w_rows, x_rows, cols) };
                    unsafe {
                        for wr in 0..4 {
                            for xi in 0..4 {
                                let v = tile[wr][xi] as f32 * ws[wr] * xs[i + xi] + bs[wr];
                                out_ptr.write((i + xi) * rows + r + wr, v);
                            }
                        }
                    }
                    i += 4;
                }
                while i < m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let acc = unsafe { x86_kernels::dot_4x1_avx2(w_rows, x_row, cols) };
                    unsafe {
                        for wr in 0..4 {
                            out_ptr
                                .write(i * rows + r + wr, acc[wr] as f32 * ws[wr] * xs[i] + bs[wr]);
                        }
                    }
                    i += 1;
                }
                r += 4;
            }
            while r < row_end {
                let w_row = &self.weights[r * cols..(r + 1) * cols];
                let w_scale = self.scales[r];
                let b_val = bias.map_or(0.0, |b| b[r]);
                for i in 0..m {
                    let x_row = &xq[i * cols..(i + 1) * cols];
                    let acc = unsafe { x86_kernels::dot_1x1_avx2(w_row, x_row, cols) };
                    unsafe { out_ptr.write(i * rows + r, acc as f32 * w_scale * xs[i] + b_val) };
                }
                r += 1;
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
mod aarch64_kernels {
    use std::arch::aarch64::{
        int8x16_t, int32x4_t, vabsq_f32, vaddvq_s32, vcombine_s8, vcombine_s16, vcvtnq_s32_f32,
        vdotq_s32, vdupq_n_f32, vdupq_n_s8, vdupq_n_s32, vld1q_f32, vld1q_s8, vmaxq_f32, vmaxq_s8,
        vmaxvq_f32, vminq_s8, vmulq_f32, vqmovn_s16, vqmovn_s32, vst1q_s8, vst1q_s32,
    };

    /// ARMv8.6 `smmla`（2×8 `i8` × 8×2 `i8` → 2×2 `i32` 累加，64 次乘加 / 条指令）。
    #[inline]
    #[target_feature(enable = "neon,i8mm")]
    unsafe fn vmmlaq_s32(mut acc: int32x4_t, a: int8x16_t, b: int8x16_t) -> int32x4_t {
        unsafe {
            std::arch::asm!(
                "smmla {acc:v}.4s, {a:v}.16b, {b:v}.16b",
                acc = inout(vreg) acc,
                a = in(vreg) a,
                b = in(vreg) b,
                options(pure, nomem, nostack),
            );
        }
        acc
    }

    #[target_feature(enable = "neon")]
    pub(super) unsafe fn quantize_rows_neon(
        x: &[f32],
        m: usize,
        cols: usize,
        xq: &mut [i8],
        xs: &mut [f32],
    ) {
        let min_q = vdupq_n_s8(-127);
        let max_q = vdupq_n_s8(127);
        for i in 0..m {
            let src = &x[i * cols..(i + 1) * cols];
            let dst = &mut xq[i * cols..(i + 1) * cols];
            let mut max_v = vdupq_n_f32(0.0);
            let mut k = 0;
            while k < cols {
                unsafe {
                    let a0 = vabsq_f32(vld1q_f32(src.as_ptr().add(k)));
                    let a1 = vabsq_f32(vld1q_f32(src.as_ptr().add(k + 4)));
                    let a2 = vabsq_f32(vld1q_f32(src.as_ptr().add(k + 8)));
                    let a3 = vabsq_f32(vld1q_f32(src.as_ptr().add(k + 12)));
                    max_v = vmaxq_f32(max_v, vmaxq_f32(vmaxq_f32(a0, a1), vmaxq_f32(a2, a3)));
                }
                k += 16;
            }
            let max_abs = vmaxvq_f32(max_v);
            let scale = max_abs / 127.0;
            let inv = if scale > 0.0 { 1.0 / scale } else { 0.0 };
            xs[i] = scale;
            let inv_v = vdupq_n_f32(inv);
            k = 0;
            while k < cols {
                unsafe {
                    let q0 = vcvtnq_s32_f32(vmulq_f32(vld1q_f32(src.as_ptr().add(k)), inv_v));
                    let q1 = vcvtnq_s32_f32(vmulq_f32(vld1q_f32(src.as_ptr().add(k + 4)), inv_v));
                    let q2 = vcvtnq_s32_f32(vmulq_f32(vld1q_f32(src.as_ptr().add(k + 8)), inv_v));
                    let q3 = vcvtnq_s32_f32(vmulq_f32(vld1q_f32(src.as_ptr().add(k + 12)), inv_v));
                    let n0 = vcombine_s16(vqmovn_s32(q0), vqmovn_s32(q1));
                    let n1 = vcombine_s16(vqmovn_s32(q2), vqmovn_s32(q3));
                    let packed = vminq_s8(
                        vmaxq_s8(vcombine_s8(vqmovn_s16(n0), vqmovn_s16(n1)), min_q),
                        max_q,
                    );
                    vst1q_s8(dst.as_mut_ptr().add(k), packed);
                }
                k += 16;
            }
        }
    }

    /// ARMv8.6 `i8mm` 8×8 微内核：16 路累加器，每次 K+=8 仅 8 次访存完成 16 条 `smmla`（1024 次 int8 乘加）。
    #[target_feature(enable = "neon,i8mm")]
    pub(super) unsafe fn tile_8x8_i8mm(
        wps: [&[i8]; 4],
        xps: [&[i8]; 4],
        cols: usize,
    ) -> [[i32; 8]; 8] {
        let mut c = [[vdupq_n_s32(0); 4]; 4];
        let chunks = cols / 8;
        let mut step = 0;
        while step < chunks {
            let off = step * 16;
            unsafe {
                let x0 = vld1q_s8(xps[0].as_ptr().add(off));
                let x1 = vld1q_s8(xps[1].as_ptr().add(off));
                let x2 = vld1q_s8(xps[2].as_ptr().add(off));
                let x3 = vld1q_s8(xps[3].as_ptr().add(off));
                let w0 = vld1q_s8(wps[0].as_ptr().add(off));
                c[0][0] = vmmlaq_s32(c[0][0], w0, x0);
                c[0][1] = vmmlaq_s32(c[0][1], w0, x1);
                c[0][2] = vmmlaq_s32(c[0][2], w0, x2);
                c[0][3] = vmmlaq_s32(c[0][3], w0, x3);
                let w1 = vld1q_s8(wps[1].as_ptr().add(off));
                c[1][0] = vmmlaq_s32(c[1][0], w1, x0);
                c[1][1] = vmmlaq_s32(c[1][1], w1, x1);
                c[1][2] = vmmlaq_s32(c[1][2], w1, x2);
                c[1][3] = vmmlaq_s32(c[1][3], w1, x3);
                let w2 = vld1q_s8(wps[2].as_ptr().add(off));
                c[2][0] = vmmlaq_s32(c[2][0], w2, x0);
                c[2][1] = vmmlaq_s32(c[2][1], w2, x1);
                c[2][2] = vmmlaq_s32(c[2][2], w2, x2);
                c[2][3] = vmmlaq_s32(c[2][3], w2, x3);
                let w3 = vld1q_s8(wps[3].as_ptr().add(off));
                c[3][0] = vmmlaq_s32(c[3][0], w3, x0);
                c[3][1] = vmmlaq_s32(c[3][1], w3, x1);
                c[3][2] = vmmlaq_s32(c[3][2], w3, x2);
                c[3][3] = vmmlaq_s32(c[3][3], w3, x3);
            }
            step += 1;
        }
        let mut out = [[0i32; 8]; 8];
        for wp in 0..4 {
            for xp in 0..4 {
                let mut a = [0i32; 4];
                unsafe { vst1q_s32(a.as_mut_ptr(), c[wp][xp]) };
                out[wp * 2][xp * 2] = a[0];
                out[wp * 2][xp * 2 + 1] = a[1];
                out[wp * 2 + 1][xp * 2] = a[2];
                out[wp * 2 + 1][xp * 2 + 1] = a[3];
            }
        }
        out
    }

    #[target_feature(enable = "neon,i8mm")]
    pub(super) unsafe fn tile_8x4_i8mm(
        wps: [&[i8]; 4],
        xps: [&[i8]; 2],
        cols: usize,
    ) -> [[i32; 4]; 8] {
        let mut c = [[vdupq_n_s32(0); 2]; 4];
        let chunks = cols / 8;
        for step in 0..chunks {
            let off = step * 16;
            unsafe {
                let x0 = vld1q_s8(xps[0].as_ptr().add(off));
                let x1 = vld1q_s8(xps[1].as_ptr().add(off));
                for wp in 0..4 {
                    let w = vld1q_s8(wps[wp].as_ptr().add(off));
                    c[wp][0] = vmmlaq_s32(c[wp][0], w, x0);
                    c[wp][1] = vmmlaq_s32(c[wp][1], w, x1);
                }
            }
        }
        let mut out = [[0i32; 4]; 8];
        for wp in 0..4 {
            for xp in 0..2 {
                let mut a = [0i32; 4];
                unsafe { vst1q_s32(a.as_mut_ptr(), c[wp][xp]) };
                out[wp * 2][xp * 2] = a[0];
                out[wp * 2][xp * 2 + 1] = a[1];
                out[wp * 2 + 1][xp * 2] = a[2];
                out[wp * 2 + 1][xp * 2 + 1] = a[3];
            }
        }
        out
    }

    #[target_feature(enable = "neon,i8mm")]
    pub(super) unsafe fn tile_8x2_i8mm(wps: [&[i8]; 4], xp0: &[i8], cols: usize) -> [[i32; 2]; 8] {
        let mut c = [vdupq_n_s32(0); 4];
        let chunks = cols / 8;
        for step in 0..chunks {
            let off = step * 16;
            unsafe {
                let x0 = vld1q_s8(xp0.as_ptr().add(off));
                for wp in 0..4 {
                    let w = vld1q_s8(wps[wp].as_ptr().add(off));
                    c[wp] = vmmlaq_s32(c[wp], w, x0);
                }
            }
        }
        let mut out = [[0i32; 2]; 8];
        for wp in 0..4 {
            let mut a = [0i32; 4];
            unsafe { vst1q_s32(a.as_mut_ptr(), c[wp]) };
            out[wp * 2] = [a[0], a[1]];
            out[wp * 2 + 1] = [a[2], a[3]];
        }
        out
    }

    #[target_feature(enable = "neon,i8mm")]
    pub(super) unsafe fn tile_2x2_i8mm(wp0: &[i8], xp0: &[i8], cols: usize) -> [[i32; 2]; 2] {
        let mut c = vdupq_n_s32(0);
        let chunks = cols / 8;
        for step in 0..chunks {
            let off = step * 16;
            unsafe {
                let w = vld1q_s8(wp0.as_ptr().add(off));
                let x = vld1q_s8(xp0.as_ptr().add(off));
                c = vmmlaq_s32(c, w, x);
            }
        }
        let mut a = [0i32; 4];
        unsafe { vst1q_s32(a.as_mut_ptr(), c) };
        [[a[0], a[1]], [a[2], a[3]]]
    }

    #[target_feature(enable = "neon,dotprod")]
    pub(super) unsafe fn tile_4x4_dotprod(
        w: [&[i8]; 4],
        x: [&[i8]; 4],
        cols: usize,
    ) -> [[i32; 4]; 4] {
        let mut acc = [[vdupq_n_s32(0); 4]; 4];
        let mut k = 0;
        while k < cols {
            unsafe {
                let xv0 = vld1q_s8(x[0].as_ptr().add(k));
                let xv1 = vld1q_s8(x[1].as_ptr().add(k));
                let xv2 = vld1q_s8(x[2].as_ptr().add(k));
                let xv3 = vld1q_s8(x[3].as_ptr().add(k));
                for wr in 0..4 {
                    let wv = vld1q_s8(w[wr].as_ptr().add(k));
                    acc[wr][0] = vdotq_s32(acc[wr][0], wv, xv0);
                    acc[wr][1] = vdotq_s32(acc[wr][1], wv, xv1);
                    acc[wr][2] = vdotq_s32(acc[wr][2], wv, xv2);
                    acc[wr][3] = vdotq_s32(acc[wr][3], wv, xv3);
                }
            }
            k += 16;
        }
        let mut out = [[0i32; 4]; 4];
        for wr in 0..4 {
            for xi in 0..4 {
                out[wr][xi] = vaddvq_s32(acc[wr][xi]);
            }
        }
        out
    }

    #[target_feature(enable = "neon,dotprod")]
    pub(super) unsafe fn dot_4x1_dotprod(w: [&[i8]; 4], x: &[i8], cols: usize) -> [i32; 4] {
        let mut a0 = vdupq_n_s32(0);
        let mut a1 = vdupq_n_s32(0);
        let mut a2 = vdupq_n_s32(0);
        let mut a3 = vdupq_n_s32(0);
        let mut k = 0;
        while k < cols {
            unsafe {
                let xv = vld1q_s8(x.as_ptr().add(k));
                a0 = vdotq_s32(a0, vld1q_s8(w[0].as_ptr().add(k)), xv);
                a1 = vdotq_s32(a1, vld1q_s8(w[1].as_ptr().add(k)), xv);
                a2 = vdotq_s32(a2, vld1q_s8(w[2].as_ptr().add(k)), xv);
                a3 = vdotq_s32(a3, vld1q_s8(w[3].as_ptr().add(k)), xv);
            }
            k += 16;
        }
        [
            vaddvq_s32(a0),
            vaddvq_s32(a1),
            vaddvq_s32(a2),
            vaddvq_s32(a3),
        ]
    }

    #[target_feature(enable = "neon,dotprod")]
    pub(super) unsafe fn dot_1x1_dotprod(w: &[i8], x: &[i8], cols: usize) -> i32 {
        let mut acc = vdupq_n_s32(0);
        let mut k = 0;
        while k < cols {
            unsafe {
                acc = vdotq_s32(
                    acc,
                    vld1q_s8(w.as_ptr().add(k)),
                    vld1q_s8(x.as_ptr().add(k)),
                );
            }
            k += 16;
        }
        vaddvq_s32(acc)
    }
}

#[cfg(target_arch = "x86_64")]
mod x86_kernels {
    use std::arch::x86_64::{
        __m256i, __m512i, _mm_add_epi32, _mm_cvtsi128_si32, _mm_hadd_epi32, _mm256_abs_epi8,
        _mm256_add_epi8, _mm256_add_epi32, _mm256_andnot_ps, _mm256_castsi256_si128,
        _mm256_cvtps_epi32, _mm256_extracti128_si256, _mm256_loadu_ps, _mm256_loadu_si256,
        _mm256_madd_epi16, _mm256_maddubs_epi16, _mm256_max_epi8, _mm256_max_ps, _mm256_min_epi8,
        _mm256_mul_ps, _mm256_packs_epi16, _mm256_packs_epi32, _mm256_permute4x64_epi64,
        _mm256_set1_epi8, _mm256_set1_epi16, _mm256_set1_ps, _mm256_setzero_ps,
        _mm256_setzero_si256, _mm256_sign_epi8, _mm256_storeu_si256, _mm512_dpbusd_epi32,
        _mm512_extracti32x8_epi32, _mm512_loadu_si512, _mm512_setzero_si512,
    };

    #[inline]
    #[target_feature(enable = "avx2")]
    unsafe fn hsum_i32_avx2(v: __m256i) -> i32 {
        let hi = _mm256_extracti128_si256(v, 1);
        let lo = _mm256_castsi256_si128(v);
        let s = _mm_add_epi32(lo, hi);
        let s = _mm_hadd_epi32(s, s);
        let s = _mm_hadd_epi32(s, s);
        _mm_cvtsi128_si32(s)
    }

    #[inline]
    #[target_feature(enable = "avx512f,avx512bw,avx512dq,avx512vl,avx512vnni")]
    unsafe fn hsum_i32_avx512(v: __m512i) -> i32 {
        let lo = _mm512_extracti32x8_epi32(v, 0);
        let hi = _mm512_extracti32x8_epi32(v, 1);
        unsafe { hsum_i32_avx2(_mm256_add_epi32(lo, hi)) }
    }

    #[target_feature(enable = "avx2,fma")]
    pub(super) unsafe fn quantize_rows_avx2(
        x: &[f32],
        m: usize,
        cols: usize,
        xq: &mut [i8],
        mut xu: Option<&mut [u8]>,
        xs: &mut [f32],
    ) {
        let sign_mask = _mm256_set1_ps(-0.0);
        let min_q = _mm256_set1_epi8(-127);
        let max_q = _mm256_set1_epi8(127);
        let bias128 = _mm256_set1_epi8(-128i8);
        for i in 0..m {
            let src = &x[i * cols..(i + 1) * cols];
            let dst = &mut xq[i * cols..(i + 1) * cols];
            let mut max_v = _mm256_setzero_ps();
            let mut k = 0;
            while k < cols {
                unsafe {
                    let a0 = _mm256_andnot_ps(sign_mask, _mm256_loadu_ps(src.as_ptr().add(k)));
                    let a1 = _mm256_andnot_ps(sign_mask, _mm256_loadu_ps(src.as_ptr().add(k + 8)));
                    let a2 = _mm256_andnot_ps(sign_mask, _mm256_loadu_ps(src.as_ptr().add(k + 16)));
                    let a3 = _mm256_andnot_ps(sign_mask, _mm256_loadu_ps(src.as_ptr().add(k + 24)));
                    max_v = _mm256_max_ps(
                        max_v,
                        _mm256_max_ps(_mm256_max_ps(a0, a1), _mm256_max_ps(a2, a3)),
                    );
                }
                k += 32;
            }
            let mut tmp = [0f32; 8];
            unsafe { std::arch::x86_64::_mm256_storeu_ps(tmp.as_mut_ptr(), max_v) };
            let max_abs = tmp.iter().copied().fold(0.0f32, f32::max);
            let scale = max_abs / 127.0;
            let inv = if scale > 0.0 { 1.0 / scale } else { 0.0 };
            xs[i] = scale;
            let inv_v = _mm256_set1_ps(inv);
            k = 0;
            while k < cols {
                unsafe {
                    let q0 = _mm256_cvtps_epi32(_mm256_mul_ps(
                        _mm256_loadu_ps(src.as_ptr().add(k)),
                        inv_v,
                    ));
                    let q1 = _mm256_cvtps_epi32(_mm256_mul_ps(
                        _mm256_loadu_ps(src.as_ptr().add(k + 8)),
                        inv_v,
                    ));
                    let q2 = _mm256_cvtps_epi32(_mm256_mul_ps(
                        _mm256_loadu_ps(src.as_ptr().add(k + 16)),
                        inv_v,
                    ));
                    let q3 = _mm256_cvtps_epi32(_mm256_mul_ps(
                        _mm256_loadu_ps(src.as_ptr().add(k + 24)),
                        inv_v,
                    ));
                    let p01 = _mm256_permute4x64_epi64(_mm256_packs_epi32(q0, q1), 0xD8);
                    let p23 = _mm256_permute4x64_epi64(_mm256_packs_epi32(q2, q3), 0xD8);
                    let packed = _mm256_permute4x64_epi64(_mm256_packs_epi16(p01, p23), 0xD8);
                    let clamped = _mm256_min_epi8(_mm256_max_epi8(packed, min_q), max_q);
                    _mm256_storeu_si256(dst.as_mut_ptr().add(k) as *mut __m256i, clamped);
                    if let Some(u_buf) = xu.as_deref_mut() {
                        let u_vec = _mm256_add_epi8(clamped, bias128);
                        _mm256_storeu_si256(
                            u_buf.as_mut_ptr().add(i * cols + k) as *mut __m256i,
                            u_vec,
                        );
                    }
                }
                k += 32;
            }
        }
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512dq,avx512vl,avx512vnni")]
    pub(super) unsafe fn tile_4x4_vnni(
        w: [&[i8]; 4],
        xu: [&[u8]; 4],
        cols: usize,
    ) -> [[i32; 4]; 4] {
        let mut acc = [[_mm512_setzero_si512(); 4]; 4];
        let mut k = 0;
        while k + 64 <= cols {
            unsafe {
                let x0 = _mm512_loadu_si512(xu[0].as_ptr().add(k) as *const _);
                let x1 = _mm512_loadu_si512(xu[1].as_ptr().add(k) as *const _);
                let x2 = _mm512_loadu_si512(xu[2].as_ptr().add(k) as *const _);
                let x3 = _mm512_loadu_si512(xu[3].as_ptr().add(k) as *const _);
                for wr in 0..4 {
                    let wv = _mm512_loadu_si512(w[wr].as_ptr().add(k) as *const _);
                    acc[wr][0] = _mm512_dpbusd_epi32(acc[wr][0], x0, wv);
                    acc[wr][1] = _mm512_dpbusd_epi32(acc[wr][1], x1, wv);
                    acc[wr][2] = _mm512_dpbusd_epi32(acc[wr][2], x2, wv);
                    acc[wr][3] = _mm512_dpbusd_epi32(acc[wr][3], x3, wv);
                }
            }
            k += 64;
        }
        let mut out = [[0i32; 4]; 4];
        for wr in 0..4 {
            for xi in 0..4 {
                out[wr][xi] = unsafe { hsum_i32_avx512(acc[wr][xi]) };
            }
        }
        if k < cols {
            for wr in 0..4 {
                for xi in 0..4 {
                    let mut rem = 0i32;
                    for j in k..cols {
                        rem += i32::from(xu[xi][j]) * i32::from(w[wr][j]);
                    }
                    out[wr][xi] += rem;
                }
            }
        }
        out
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512dq,avx512vl,avx512vnni")]
    pub(super) unsafe fn dot_4x1_vnni(w: [&[i8]; 4], xu: &[u8], cols: usize) -> [i32; 4] {
        let mut a0 = _mm512_setzero_si512();
        let mut a1 = _mm512_setzero_si512();
        let mut a2 = _mm512_setzero_si512();
        let mut a3 = _mm512_setzero_si512();
        let mut k = 0;
        while k + 64 <= cols {
            unsafe {
                let xv = _mm512_loadu_si512(xu.as_ptr().add(k) as *const _);
                a0 = _mm512_dpbusd_epi32(
                    a0,
                    xv,
                    _mm512_loadu_si512(w[0].as_ptr().add(k) as *const _),
                );
                a1 = _mm512_dpbusd_epi32(
                    a1,
                    xv,
                    _mm512_loadu_si512(w[1].as_ptr().add(k) as *const _),
                );
                a2 = _mm512_dpbusd_epi32(
                    a2,
                    xv,
                    _mm512_loadu_si512(w[2].as_ptr().add(k) as *const _),
                );
                a3 = _mm512_dpbusd_epi32(
                    a3,
                    xv,
                    _mm512_loadu_si512(w[3].as_ptr().add(k) as *const _),
                );
            }
            k += 64;
        }
        let mut out = unsafe {
            [
                hsum_i32_avx512(a0),
                hsum_i32_avx512(a1),
                hsum_i32_avx512(a2),
                hsum_i32_avx512(a3),
            ]
        };
        if k < cols {
            for wr in 0..4 {
                for j in k..cols {
                    out[wr] += i32::from(xu[j]) * i32::from(w[wr][j]);
                }
            }
        }
        out
    }

    #[target_feature(enable = "avx512f,avx512bw,avx512dq,avx512vl,avx512vnni")]
    pub(super) unsafe fn dot_1x1_vnni(w: &[i8], xu: &[u8], cols: usize) -> i32 {
        let mut acc = _mm512_setzero_si512();
        let mut k = 0;
        while k + 64 <= cols {
            unsafe {
                let xv = _mm512_loadu_si512(xu.as_ptr().add(k) as *const _);
                let wv = _mm512_loadu_si512(w.as_ptr().add(k) as *const _);
                acc = _mm512_dpbusd_epi32(acc, xv, wv);
            }
            k += 64;
        }
        let mut out = unsafe { hsum_i32_avx512(acc) };
        for j in k..cols {
            out += i32::from(xu[j]) * i32::from(w[j]);
        }
        out
    }

    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn tile_4x4_avx2(w: [&[i8]; 4], x: [&[i8]; 4], cols: usize) -> [[i32; 4]; 4] {
        let ones = _mm256_set1_epi16(1);
        let mut acc = [[_mm256_setzero_si256(); 4]; 4];
        let mut k = 0;
        while k < cols {
            unsafe {
                let xv = [
                    _mm256_loadu_si256(x[0].as_ptr().add(k) as *const __m256i),
                    _mm256_loadu_si256(x[1].as_ptr().add(k) as *const __m256i),
                    _mm256_loadu_si256(x[2].as_ptr().add(k) as *const __m256i),
                    _mm256_loadu_si256(x[3].as_ptr().add(k) as *const __m256i),
                ];
                let ax = [
                    _mm256_abs_epi8(xv[0]),
                    _mm256_abs_epi8(xv[1]),
                    _mm256_abs_epi8(xv[2]),
                    _mm256_abs_epi8(xv[3]),
                ];
                for wr in 0..4 {
                    let wv = _mm256_loadu_si256(w[wr].as_ptr().add(k) as *const __m256i);
                    for xi in 0..4 {
                        let sw = _mm256_sign_epi8(wv, xv[xi]);
                        let prod = _mm256_maddubs_epi16(ax[xi], sw);
                        acc[wr][xi] = _mm256_add_epi32(acc[wr][xi], _mm256_madd_epi16(prod, ones));
                    }
                }
            }
            k += 32;
        }
        let mut out = [[0i32; 4]; 4];
        for wr in 0..4 {
            for xi in 0..4 {
                out[wr][xi] = unsafe { hsum_i32_avx2(acc[wr][xi]) };
            }
        }
        out
    }

    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn dot_4x1_avx2(w: [&[i8]; 4], x: &[i8], cols: usize) -> [i32; 4] {
        let ones = _mm256_set1_epi16(1);
        let mut acc = [_mm256_setzero_si256(); 4];
        let mut k = 0;
        while k < cols {
            unsafe {
                let xv = _mm256_loadu_si256(x.as_ptr().add(k) as *const __m256i);
                let ax = _mm256_abs_epi8(xv);
                for wr in 0..4 {
                    let wv = _mm256_loadu_si256(w[wr].as_ptr().add(k) as *const __m256i);
                    let prod = _mm256_maddubs_epi16(ax, _mm256_sign_epi8(wv, xv));
                    acc[wr] = _mm256_add_epi32(acc[wr], _mm256_madd_epi16(prod, ones));
                }
            }
            k += 32;
        }
        unsafe {
            [
                hsum_i32_avx2(acc[0]),
                hsum_i32_avx2(acc[1]),
                hsum_i32_avx2(acc[2]),
                hsum_i32_avx2(acc[3]),
            ]
        }
    }

    #[target_feature(enable = "avx2")]
    pub(super) unsafe fn dot_1x1_avx2(w: &[i8], x: &[i8], cols: usize) -> i32 {
        let ones = _mm256_set1_epi16(1);
        let mut acc = _mm256_setzero_si256();
        let mut k = 0;
        while k < cols {
            unsafe {
                let xv = _mm256_loadu_si256(x.as_ptr().add(k) as *const __m256i);
                let wv = _mm256_loadu_si256(w.as_ptr().add(k) as *const __m256i);
                let prod = _mm256_maddubs_epi16(_mm256_abs_epi8(xv), _mm256_sign_epi8(wv, xv));
                acc = _mm256_add_epi32(acc, _mm256_madd_epi16(prod, ones));
            }
            k += 32;
        }
        unsafe { hsum_i32_avx2(acc) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lcg(state: &mut u64) -> f32 {
        *state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((*state >> 33) as u32) as f32 / (u32::MAX as f32 / 2.0) - 1.0
    }

    #[test]
    fn matmul_tracks_float_product_across_shapes() {
        let mut seed = 0x51a7_9c3d_1234_5678u64;
        // 覆盖 8×8 / 8×4 / 8×2 / 2×2 各类奇偶尾块以及并行切分路径
        let shapes = [
            (1, 32, 1),
            (7, 32, 3),
            (15, 64, 5),
            (17, 64, 9),
            (64, 128, 13),
            (130, 128, 37),
            (256, 256, 32),
        ];
        for (rows, cols, m) in shapes {
            let mut w = vec![0.0f32; rows * cols];
            for v in &mut w {
                *v = lcg(&mut seed);
            }
            let mut x = vec![0.0f32; m * cols];
            for v in &mut x {
                *v = lcg(&mut seed);
            }
            let mut bias = vec![0.0f32; rows];
            for v in &mut bias {
                *v = lcg(&mut seed) * 0.5;
            }

            let mat = Q8RowMatrix::quantize_from_rows(rows, cols, |r, dst| {
                dst.copy_from_slice(&w[r * cols..(r + 1) * cols]);
            })
            .expect("cols is multiple of 32");

            let mut scratch = QuantScratch::default();
            let mut out = vec![0.0f32; m * rows];
            mat.matmul_into(&x, m, Some(&bias), &mut scratch, &mut out);

            let mut max_err = 0.0f32;
            let mut ref_rms = 0.0f64;
            let mut err_rms = 0.0f64;
            for i in 0..m {
                for r in 0..rows {
                    let mut acc = bias[r] as f64;
                    for k in 0..cols {
                        acc += w[r * cols + k] as f64 * x[i * cols + k] as f64;
                    }
                    let diff = (out[i * rows + r] as f64 - acc).abs();
                    max_err = max_err.max(diff as f32);
                    ref_rms += acc * acc;
                    err_rms += diff * diff;
                }
            }
            let rel = (err_rms / ref_rms.max(1e-12)).sqrt();
            assert!(
                rel < 0.025,
                "shape=({rows},{cols},{m}) rel={rel:.4} max_err={max_err:.4}"
            );

            // 验证无 bias 分支
            mat.matmul_into(&x, m, None, &mut scratch, &mut out);
            let mut err_nobias = 0.0f64;
            let mut ref_nobias = 0.0f64;
            for i in 0..m {
                for r in 0..rows {
                    let mut acc = 0.0f64;
                    for k in 0..cols {
                        acc += w[r * cols + k] as f64 * x[i * cols + k] as f64;
                    }
                    let diff = (out[i * rows + r] as f64 - acc).abs();
                    ref_nobias += acc * acc;
                    err_nobias += diff * diff;
                }
            }
            let rel_nb = (err_nobias / ref_nobias.max(1e-12)).sqrt();
            assert!(
                rel_nb < 0.025,
                "nobias shape=({rows},{cols},{m}) rel={rel_nb:.4}"
            );
        }
    }
}
