//! Q8 矩阵乘的 x86_64 AVX2 + FMA 内核：激活量化、反量化与 1×1 / 4×1 / 1×4 / 4×4 点积。

use std::arch::x86_64::{
    __m256, _mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_loadl_epi64, _mm_max_ps, _mm_max_ss,
    _mm_movehl_ps, _mm_shuffle_ps, _mm256_andnot_ps, _mm256_castps256_ps128, _mm256_cvtepi8_epi32,
    _mm256_cvtepi32_ps, _mm256_cvtps_epi32, _mm256_extractf128_ps, _mm256_fmadd_ps,
    _mm256_loadu_ps, _mm256_loadu_si256, _mm256_madd_epi16, _mm256_maddubs_epi16, _mm256_max_ps,
    _mm256_min_ps, _mm256_mul_ps, _mm256_packs_epi16, _mm256_packs_epi32,
    _mm256_permutevar8x32_epi32, _mm256_set1_epi16, _mm256_set1_ps, _mm256_setr_epi32,
    _mm256_setzero_ps, _mm256_sign_epi8, _mm256_storeu_ps, _mm256_storeu_si256,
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

pub(super) fn dot_q8_4x1_checked(w: [&[i8]; 4], ws: [&[f32]; 4], x: &[i8], xs: &[f32]) -> [f32; 4] {
    // SAFETY：同上
    unsafe { dot_q8_1x4(x, xs, w, ws) }
}

pub(super) fn dot_q8_1x4_checked(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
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

                let p0 =
                    _mm256_madd_epi16(_mm256_maddubs_epi16(aw0, _mm256_sign_epi8(xv, wv0)), ones);
                acc0[k] =
                    _mm256_fmadd_ps(_mm256_cvtepi32_ps(p0), _mm256_set1_ps(ws0 * xsk), acc0[k]);

                let p1 =
                    _mm256_madd_epi16(_mm256_maddubs_epi16(aw1, _mm256_sign_epi8(xv, wv1)), ones);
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
