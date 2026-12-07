//! Q8 矩阵乘的 x86_64 AVX-512 VNNI 内核（`vpdpbusd`）。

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
            let p32 =
                _mm256_dpbusd_epi32(zero256, _mm256_sign_epi8(wv, wv), _mm256_sign_epi8(xv, wv));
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

                let p0 =
                    _mm512_dpbusd_epi32(zero512, aw0, _mm512_mask_sub_epi8(xv, neg0, zero512, xv));
                acc[0][k] = _mm512_fmadd_ps(
                    _mm512_cvtepi32_ps(p0),
                    scale_pair(ws_lo[0] * x_lo, ws_hi[0] * x_hi),
                    acc[0][k],
                );

                let p1 =
                    _mm512_dpbusd_epi32(zero512, aw1, _mm512_mask_sub_epi8(xv, neg1, zero512, xv));
                acc[1][k] = _mm512_fmadd_ps(
                    _mm512_cvtepi32_ps(p1),
                    scale_pair(ws_lo[1] * x_lo, ws_hi[1] * x_hi),
                    acc[1][k],
                );

                let p2 =
                    _mm512_dpbusd_epi32(zero512, aw2, _mm512_mask_sub_epi8(xv, neg2, zero512, xv));
                acc[2][k] = _mm512_fmadd_ps(
                    _mm512_cvtepi32_ps(p2),
                    scale_pair(ws_lo[2] * x_lo, ws_hi[2] * x_hi),
                    acc[2][k],
                );

                let p3 =
                    _mm512_dpbusd_epi32(zero512, aw3, _mm512_mask_sub_epi8(xv, neg3, zero512, xv));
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
