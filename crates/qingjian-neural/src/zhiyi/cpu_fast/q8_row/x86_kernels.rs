//! 按行 int8 矩阵乘的 x86_64 内核：AVX-512 VNNI 与 AVX2 的分块点积、激活量化。

use std::arch::x86_64::{
    __m256i, __m512i, _mm_add_epi32, _mm_cvtsi128_si32, _mm_hadd_epi32, _mm256_abs_epi8,
    _mm256_add_epi8, _mm256_add_epi32, _mm256_andnot_ps, _mm256_castsi256_si128,
    _mm256_cvtps_epi32, _mm256_extracti128_si256, _mm256_loadu_ps, _mm256_loadu_si256,
    _mm256_madd_epi16, _mm256_maddubs_epi16, _mm256_max_epi8, _mm256_max_ps, _mm256_min_epi8,
    _mm256_mul_ps, _mm256_packs_epi16, _mm256_packs_epi32, _mm256_permute4x64_epi64,
    _mm256_set1_epi8, _mm256_set1_epi16, _mm256_set1_ps, _mm256_setzero_ps, _mm256_setzero_si256,
    _mm256_sign_epi8, _mm256_storeu_si256, _mm512_dpbusd_epi32, _mm512_extracti32x8_epi32,
    _mm512_loadu_si512, _mm512_setzero_si512,
};

use rayon::prelude::{IntoParallelIterator, ParallelIterator};

use super::{Q8RowMatrix, QuantScratch, SendMutPtr};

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
                let q0 =
                    _mm256_cvtps_epi32(_mm256_mul_ps(_mm256_loadu_ps(src.as_ptr().add(k)), inv_v));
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
pub(super) unsafe fn tile_4x4_vnni(w: [&[i8]; 4], xu: [&[u8]; 4], cols: usize) -> [[i32; 4]; 4] {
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
            a0 = _mm512_dpbusd_epi32(a0, xv, _mm512_loadu_si512(w[0].as_ptr().add(k) as *const _));
            a1 = _mm512_dpbusd_epi32(a1, xv, _mm512_loadu_si512(w[1].as_ptr().add(k) as *const _));
            a2 = _mm512_dpbusd_epi32(a2, xv, _mm512_loadu_si512(w[2].as_ptr().add(k) as *const _));
            a3 = _mm512_dpbusd_epi32(a3, xv, _mm512_loadu_si512(w[3].as_ptr().add(k) as *const _));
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

impl Q8RowMatrix {
    pub(super) fn matmul_avx512_vnni(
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
                    let tile = unsafe { tile_4x4_vnni(w_rows, x_rows, cols) };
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
                    let acc = unsafe { dot_4x1_vnni(w_rows, x_row, cols) };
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
                    let acc = unsafe { dot_1x1_vnni(w_row, x_row, cols) };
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

    pub(super) fn matmul_avx2(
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
                    let tile = unsafe { tile_4x4_avx2(w_rows, x_rows, cols) };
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
                    let acc = unsafe { dot_4x1_avx2(w_rows, x_row, cols) };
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
                    let acc = unsafe { dot_1x1_avx2(w_row, x_row, cols) };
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
