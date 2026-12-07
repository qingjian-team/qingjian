//! 快路径用的向量算子：逐元素加、LayerNorm、GELU、点积与 axpy，按 CPU 特性分发到 NEON / AVX2。

use rayon::prelude::{ParallelIterator, ParallelSliceMut};

#[inline]
pub(super) fn add_inplace(dst: &mut [f32], src: &[f32]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: 已检测 AVX2，dst 与 src 等长
        unsafe { add_inplace_avx2(dst, src) };
        return;
    }
    for (d, &s) in dst.iter_mut().zip(src) {
        *d += s;
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn add_inplace_avx2(dst: &mut [f32], src: &[f32]) {
    use std::arch::x86_64::{_mm256_add_ps, _mm256_loadu_ps, _mm256_storeu_ps};
    let n = dst.len();
    let mut i = 0;
    while i + 16 <= n {
        // SAFETY: i + 16 <= n
        unsafe {
            let a0 = _mm256_loadu_ps(dst.as_ptr().add(i));
            let b0 = _mm256_loadu_ps(src.as_ptr().add(i));
            let a1 = _mm256_loadu_ps(dst.as_ptr().add(i + 8));
            let b1 = _mm256_loadu_ps(src.as_ptr().add(i + 8));
            _mm256_storeu_ps(dst.as_mut_ptr().add(i), _mm256_add_ps(a0, b0));
            _mm256_storeu_ps(dst.as_mut_ptr().add(i + 8), _mm256_add_ps(a1, b1));
        }
        i += 16;
    }
    while i < n {
        // SAFETY: i < n
        unsafe { *dst.get_unchecked_mut(i) += *src.get_unchecked(i) };
        i += 1;
    }
}

pub(super) fn layer_norm_rows(
    x: &[f32],
    m: usize,
    c: usize,
    gamma: &[f32],
    beta: &[f32],
    out: &mut [f32],
) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
        // SAFETY: 已检测 AVX2 + FMA
        unsafe { layer_norm_rows_avx2(x, m, c, gamma, beta, out) };
        return;
    }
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

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn layer_norm_rows_avx2(
    x: &[f32],
    m: usize,
    c: usize,
    gamma: &[f32],
    beta: &[f32],
    out: &mut [f32],
) {
    use std::arch::x86_64::{
        _mm256_add_ps, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_mul_ps, _mm256_set1_ps,
        _mm256_setzero_ps, _mm256_storeu_ps, _mm256_sub_ps,
    };
    let inv_c = 1.0 / c as f32;
    for row in 0..m {
        let src = &x[row * c..(row + 1) * c];
        let dst = &mut out[row * c..(row + 1) * c];
        let mut acc0 = _mm256_setzero_ps();
        let mut acc1 = _mm256_setzero_ps();
        let mut i = 0;
        while i + 16 <= c {
            // SAFETY: i + 16 <= c
            unsafe {
                acc0 = _mm256_add_ps(acc0, _mm256_loadu_ps(src.as_ptr().add(i)));
                acc1 = _mm256_add_ps(acc1, _mm256_loadu_ps(src.as_ptr().add(i + 8)));
            }
            i += 16;
        }
        let mut sum = hsum256_avx2(_mm256_add_ps(acc0, acc1));
        while i < c {
            // SAFETY: i < c
            unsafe { sum += *src.get_unchecked(i) };
            i += 1;
        }
        let mean = sum * inv_c;
        let vmean = _mm256_set1_ps(mean);

        let mut var0 = _mm256_setzero_ps();
        let mut var1 = _mm256_setzero_ps();
        i = 0;
        while i + 16 <= c {
            // SAFETY: i + 16 <= c
            unsafe {
                let d0 = _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i)), vmean);
                let d1 = _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i + 8)), vmean);
                var0 = _mm256_fmadd_ps(d0, d0, var0);
                var1 = _mm256_fmadd_ps(d1, d1, var1);
            }
            i += 16;
        }
        let mut var = hsum256_avx2(_mm256_add_ps(var0, var1));
        while i < c {
            // SAFETY: i < c
            unsafe {
                let d = *src.get_unchecked(i) - mean;
                var += d * d;
            }
            i += 1;
        }
        let inv_std = 1.0 / (var * inv_c + 1e-5).sqrt();
        let vinv = _mm256_set1_ps(inv_std);
        i = 0;
        while i + 8 <= c {
            // SAFETY: i + 8 <= c
            unsafe {
                let d = _mm256_mul_ps(
                    _mm256_sub_ps(_mm256_loadu_ps(src.as_ptr().add(i)), vmean),
                    vinv,
                );
                let g = _mm256_loadu_ps(gamma.as_ptr().add(i));
                let b = _mm256_loadu_ps(beta.as_ptr().add(i));
                _mm256_storeu_ps(dst.as_mut_ptr().add(i), _mm256_fmadd_ps(d, g, b));
            }
            i += 8;
        }
        while i < c {
            // SAFETY: i < c
            unsafe {
                *dst.get_unchecked_mut(i) =
                    (*src.get_unchecked(i) - mean) * inv_std * *gamma.get_unchecked(i)
                        + *beta.get_unchecked(i);
            }
            i += 1;
        }
    }
}

#[inline]
pub(super) fn gelu_erf_chunk(values: &mut [f32]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
        // SAFETY: 已检测 AVX2 + FMA
        unsafe { gelu_erf_chunk_avx2(values) };
        return;
    }
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: aarch64 必带 NEON
        unsafe { gelu_erf_chunk_neon(values) };
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        const INV_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
        for v in values.iter_mut() {
            let x = *v;
            let z = (x * INV_SQRT_2).abs();
            let t = 1.0 / (1.0 + 0.3275911 * z);
            let poly = t
                * (0.254_829_6
                    + t * (-0.284_496_72
                        + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let erf_abs = 1.0 - poly * (-z * z).exp();
            let erf = if x < 0.0 { -erf_abs } else { erf_abs };
            *v = 0.5 * x * (1.0 + erf);
        }
    }
}

/// ARM64 NEON 4 路向量化 `gelu_erf`（同 AVX2 的 5 阶极小极大展开，精度 `< 1e-6`）。
#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn gelu_erf_chunk_neon(values: &mut [f32]) {
    use std::arch::aarch64::{
        vabsq_f32, vaddq_f32, vaddq_s32, vandq_u32, vcvtnq_s32_f32, vcvtq_f32_s32, vdivq_f32,
        vdupq_n_f32, vdupq_n_s32, vdupq_n_u32, vfmaq_f32, vfmsq_f32, vld1q_f32, vminq_f32,
        vmulq_f32, vnegq_f32, vorrq_u32, vreinterpretq_f32_s32, vreinterpretq_f32_u32,
        vreinterpretq_u32_f32, vshlq_n_s32, vst1q_f32,
    };
    const INV_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let sign_mask = vdupq_n_u32(0x8000_0000);
    let inv_sqrt2 = vdupq_n_f32(INV_SQRT_2);
    let one = vdupq_n_f32(1.0);
    let half = vdupq_n_f32(0.5);
    let p_k = vdupq_n_f32(0.327_591_1);
    let a1 = vdupq_n_f32(0.254_829_6);
    let a2 = vdupq_n_f32(-0.284_496_72);
    let a3 = vdupq_n_f32(1.421_413_8);
    let a4 = vdupq_n_f32(-1.453_152_1);
    let a5 = vdupq_n_f32(1.061_405_4);
    let clamp_y = vdupq_n_f32(18.0);
    let neg_inv_ln2 = vdupq_n_f32(-std::f32::consts::LOG2_E);
    let ln2_hi = vdupq_n_f32(0.693_145_75);
    let ln2_lo = vdupq_n_f32(1.428_606_8e-6);
    let c2 = vdupq_n_f32(0.5);
    let c3 = vdupq_n_f32(0.166_666_67);
    let c4 = vdupq_n_f32(0.041_666_668);
    let c5 = vdupq_n_f32(0.008_333_334);
    let c6 = vdupq_n_f32(0.001_388_888_9);
    let bias127 = vdupq_n_s32(127);

    let n = values.len();
    let mut i = 0;
    while i + 4 <= n {
        unsafe {
            let x = vld1q_f32(values.as_ptr().add(i));
            let sign_x = vandq_u32(vreinterpretq_u32_f32(x), sign_mask);
            let z = vmulq_f32(vabsq_f32(x), inv_sqrt2);
            let t = vdivq_f32(one, vfmaq_f32(one, p_k, z));
            let mut poly = vfmaq_f32(a4, a5, t);
            poly = vfmaq_f32(a3, poly, t);
            poly = vfmaq_f32(a2, poly, t);
            poly = vfmaq_f32(a1, poly, t);
            poly = vmulq_f32(poly, t);

            let y = vminq_f32(vmulq_f32(z, z), clamp_y);
            let ki = vcvtnq_s32_f32(vmulq_f32(y, neg_inv_ln2));
            let kf = vcvtq_f32_s32(ki);
            let r = vfmsq_f32(vfmsq_f32(vnegq_f32(y), kf, ln2_hi), kf, ln2_lo);
            let mut ep = vfmaq_f32(c5, c6, r);
            ep = vfmaq_f32(c4, ep, r);
            ep = vfmaq_f32(c3, ep, r);
            ep = vfmaq_f32(c2, ep, r);
            ep = vfmaq_f32(one, ep, r);
            ep = vfmaq_f32(one, ep, r);
            let pow2k = vreinterpretq_f32_s32(vshlq_n_s32::<23>(vaddq_s32(ki, bias127)));
            let exp_neg_zz = vmulq_f32(ep, pow2k);

            let erf_abs = vfmsq_f32(one, poly, exp_neg_zz);
            let erf = vreinterpretq_f32_u32(vorrq_u32(vreinterpretq_u32_f32(erf_abs), sign_x));
            let res = vmulq_f32(vmulq_f32(half, x), vaddq_f32(one, erf));
            vst1q_f32(values.as_mut_ptr().add(i), res);
        }
        i += 4;
    }
    while i < n {
        unsafe {
            let x = *values.get_unchecked(i);
            let z = (x * INV_SQRT_2).abs();
            let t = 1.0 / (1.0 + 0.327_591_1 * z);
            let poly = t
                * (0.254_829_6
                    + t * (-0.284_496_72
                        + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let erf_abs = 1.0 - poly * (-z * z).exp();
            let erf = if x < 0.0 { -erf_abs } else { erf_abs };
            *values.get_unchecked_mut(i) = 0.5 * x * (1.0 + erf);
        }
        i += 1;
    }
}

/// AVX2+FMA 向量化 `gelu_erf`（用 5 阶极小极大展开替代标量 CRT `expf()`，精度 `< 1e-6`）。
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn gelu_erf_chunk_avx2(values: &mut [f32]) {
    use std::arch::x86_64::{
        _MM_FROUND_NO_EXC, _MM_FROUND_TO_NEAREST_INT, _mm256_add_epi32, _mm256_add_ps,
        _mm256_and_ps, _mm256_andnot_ps, _mm256_castsi256_ps, _mm256_cvtps_epi32, _mm256_div_ps,
        _mm256_fmadd_ps, _mm256_fnmadd_ps, _mm256_loadu_ps, _mm256_min_ps, _mm256_mul_ps,
        _mm256_or_ps, _mm256_round_ps, _mm256_set1_epi32, _mm256_set1_ps, _mm256_slli_epi32,
        _mm256_storeu_ps, _mm256_sub_ps,
    };
    const INV_SQRT_2: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let sign_mask = _mm256_set1_ps(-0.0);
    let inv_sqrt2 = _mm256_set1_ps(INV_SQRT_2);
    let one = _mm256_set1_ps(1.0);
    let half = _mm256_set1_ps(0.5);
    let p_k = _mm256_set1_ps(0.327_591_1);
    let a1 = _mm256_set1_ps(0.254_829_6);
    let a2 = _mm256_set1_ps(-0.284_496_72);
    let a3 = _mm256_set1_ps(1.421_413_8);
    let a4 = _mm256_set1_ps(-1.453_152_1);
    let a5 = _mm256_set1_ps(1.061_405_4);
    let clamp_y = _mm256_set1_ps(18.0);
    let neg_inv_ln2 = _mm256_set1_ps(-std::f32::consts::LOG2_E);
    let ln2_hi = _mm256_set1_ps(0.693_145_75);
    let ln2_lo = _mm256_set1_ps(1.428_606_8e-6);
    let c2 = _mm256_set1_ps(0.5);
    let c3 = _mm256_set1_ps(0.166_666_67);
    let c4 = _mm256_set1_ps(0.041_666_668);
    let c5 = _mm256_set1_ps(0.008_333_334);
    let c6 = _mm256_set1_ps(0.001_388_888_9);
    let bias127 = _mm256_set1_epi32(127);

    let n = values.len();
    let mut i = 0;
    while i + 8 <= n {
        // SAFETY: i + 8 <= n
        unsafe {
            let x = _mm256_loadu_ps(values.as_ptr().add(i));
            let sign_x = _mm256_and_ps(x, sign_mask);
            let z = _mm256_mul_ps(_mm256_andnot_ps(sign_mask, x), inv_sqrt2);
            let t = _mm256_div_ps(one, _mm256_fmadd_ps(p_k, z, one));
            let mut poly = _mm256_fmadd_ps(a5, t, a4);
            poly = _mm256_fmadd_ps(poly, t, a3);
            poly = _mm256_fmadd_ps(poly, t, a2);
            poly = _mm256_fmadd_ps(poly, t, a1);
            poly = _mm256_mul_ps(poly, t);

            // exp(-min(z*z, 18.0))
            let y = _mm256_min_ps(_mm256_mul_ps(z, z), clamp_y);
            let kf = _mm256_round_ps::<{ _MM_FROUND_TO_NEAREST_INT | _MM_FROUND_NO_EXC }>(
                _mm256_mul_ps(y, neg_inv_ln2),
            );
            let r = _mm256_fnmadd_ps(
                kf,
                ln2_lo,
                _mm256_fnmadd_ps(kf, ln2_hi, _mm256_sub_ps(_mm256_set1_ps(0.0), y)),
            );
            let mut ep = _mm256_fmadd_ps(c6, r, c5);
            ep = _mm256_fmadd_ps(ep, r, c4);
            ep = _mm256_fmadd_ps(ep, r, c3);
            ep = _mm256_fmadd_ps(ep, r, c2);
            ep = _mm256_fmadd_ps(ep, r, one);
            ep = _mm256_fmadd_ps(ep, r, one);
            let pow2k = _mm256_castsi256_ps(_mm256_slli_epi32::<23>(_mm256_add_epi32(
                _mm256_cvtps_epi32(kf),
                bias127,
            )));
            let exp_neg_zz = _mm256_mul_ps(ep, pow2k);

            let erf_abs = _mm256_fnmadd_ps(poly, exp_neg_zz, one);
            let erf = _mm256_or_ps(erf_abs, sign_x);
            let res = _mm256_mul_ps(_mm256_mul_ps(half, x), _mm256_add_ps(one, erf));
            _mm256_storeu_ps(values.as_mut_ptr().add(i), res);
        }
        i += 8;
    }
    while i < n {
        // SAFETY: i < n
        unsafe {
            let x = *values.get_unchecked(i);
            let z = (x * INV_SQRT_2).abs();
            let t = 1.0 / (1.0 + 0.327_591_1 * z);
            let poly = t
                * (0.254_829_6
                    + t * (-0.284_496_72
                        + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let erf_abs = 1.0 - poly * (-z * z).exp();
            let erf = if x < 0.0 { -erf_abs } else { erf_abs };
            *values.get_unchecked_mut(i) = 0.5 * x * (1.0 + erf);
        }
        i += 1;
    }
}

/// 精确 `gelu_erf(x) = 0.5 * x * (1 + erf(x / sqrt(2)))`，大数据量（prefill）时自动并行。
pub(crate) fn gelu_erf_inplace(values: &mut [f32]) {
    if values.len() >= 16384 {
        values.par_chunks_mut(4096).for_each(gelu_erf_chunk);
    } else {
        gelu_erf_chunk(values);
    }
}

#[inline]
pub(crate) fn dot_f32(a: &[f32], b: &[f32]) -> f32 {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: aarch64 标配 NEON，a 与 b 等长
        unsafe { dot_f32_neon(a, b) }
    }
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY: 已检测 AVX2 + FMA，a 与 b 等长
            return unsafe { dot_f32_avx2(a, b) };
        }
        dot_f32_scalar(a, b)
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        dot_f32_scalar(a, b)
    }
}

#[cfg(not(target_arch = "aarch64"))]
#[inline]
fn dot_f32_scalar(a: &[f32], b: &[f32]) -> f32 {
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

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
fn hsum256_avx2(v: std::arch::x86_64::__m256) -> f32 {
    use std::arch::x86_64::{
        _mm_add_ps, _mm_add_ss, _mm_cvtss_f32, _mm_movehl_ps, _mm_shuffle_ps,
        _mm256_castps256_ps128, _mm256_extractf128_ps,
    };
    let low = _mm256_castps256_ps128(v);
    let high = _mm256_extractf128_ps(v, 1);
    let quad = _mm_add_ps(low, high);
    let pair = _mm_add_ps(quad, _mm_movehl_ps(quad, quad));
    let single = _mm_add_ss(pair, _mm_shuffle_ps(pair, pair, 0b01));
    _mm_cvtss_f32(single)
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn dot_f32_avx2(a: &[f32], b: &[f32]) -> f32 {
    use std::arch::x86_64::{_mm256_add_ps, _mm256_fmadd_ps, _mm256_loadu_ps, _mm256_setzero_ps};
    let n = a.len();
    let mut acc0 = _mm256_setzero_ps();
    let mut acc1 = _mm256_setzero_ps();
    let mut i = 0;
    while i + 16 <= n {
        // SAFETY: i + 16 <= n == a.len() == b.len()
        unsafe {
            acc0 = _mm256_fmadd_ps(
                _mm256_loadu_ps(a.as_ptr().add(i)),
                _mm256_loadu_ps(b.as_ptr().add(i)),
                acc0,
            );
            acc1 = _mm256_fmadd_ps(
                _mm256_loadu_ps(a.as_ptr().add(i + 8)),
                _mm256_loadu_ps(b.as_ptr().add(i + 8)),
                acc1,
            );
        }
        i += 16;
    }
    let mut sum = hsum256_avx2(_mm256_add_ps(acc0, acc1));
    while i < n {
        // SAFETY: i < n
        unsafe { sum += *a.get_unchecked(i) * *b.get_unchecked(i) };
        i += 1;
    }
    sum
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn dot_f32_neon(a: &[f32], b: &[f32]) -> f32 {
    use std::arch::aarch64::{vaddq_f32, vaddvq_f32, vdupq_n_f32, vfmaq_f32, vld1q_f32};
    let n = a.len();
    let mut acc0 = vdupq_n_f32(0.0);
    let mut acc1 = vdupq_n_f32(0.0);
    let mut i = 0;
    while i + 8 <= n {
        // SAFETY: i + 8 <= n == a.len() == b.len()
        unsafe {
            acc0 = vfmaq_f32(
                acc0,
                vld1q_f32(a.as_ptr().add(i)),
                vld1q_f32(b.as_ptr().add(i)),
            );
            acc1 = vfmaq_f32(
                acc1,
                vld1q_f32(a.as_ptr().add(i + 4)),
                vld1q_f32(b.as_ptr().add(i + 4)),
            );
        }
        i += 8;
    }
    let mut sum = vaddvq_f32(vaddq_f32(acc0, acc1));
    while i < n {
        // SAFETY: i < n
        unsafe { sum += *a.get_unchecked(i) * *b.get_unchecked(i) };
        i += 1;
    }
    sum
}

#[inline]
pub(crate) fn axpy_f32(dst: &mut [f32], src: &[f32], weight: f32) {
    #[cfg(target_arch = "aarch64")]
    {
        // SAFETY: aarch64 标配 NEON，dst 与 src 等长
        unsafe { axpy_f32_neon(dst, src, weight) }
    }
    #[cfg(target_arch = "x86_64")]
    {
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") {
            // SAFETY: 已检测 AVX2 + FMA，dst 与 src 等长
            unsafe { axpy_f32_avx2(dst, src, weight) };
            return;
        }
        for (d, &s) in dst.iter_mut().zip(src) {
            *d += weight * s;
        }
    }
    #[cfg(not(any(target_arch = "aarch64", target_arch = "x86_64")))]
    {
        for (d, &s) in dst.iter_mut().zip(src) {
            *d += weight * s;
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2,fma")]
unsafe fn axpy_f32_avx2(dst: &mut [f32], src: &[f32], weight: f32) {
    use std::arch::x86_64::{_mm256_fmadd_ps, _mm256_loadu_ps, _mm256_set1_ps, _mm256_storeu_ps};
    let n = dst.len();
    let vw = _mm256_set1_ps(weight);
    let mut i = 0;
    while i + 16 <= n {
        // SAFETY: i + 16 <= n == dst.len() == src.len()
        unsafe {
            let d0 = _mm256_fmadd_ps(
                _mm256_loadu_ps(src.as_ptr().add(i)),
                vw,
                _mm256_loadu_ps(dst.as_ptr().add(i)),
            );
            let d1 = _mm256_fmadd_ps(
                _mm256_loadu_ps(src.as_ptr().add(i + 8)),
                vw,
                _mm256_loadu_ps(dst.as_ptr().add(i + 8)),
            );
            _mm256_storeu_ps(dst.as_mut_ptr().add(i), d0);
            _mm256_storeu_ps(dst.as_mut_ptr().add(i + 8), d1);
        }
        i += 16;
    }
    while i < n {
        // SAFETY: i < n
        unsafe { *dst.get_unchecked_mut(i) += weight * *src.get_unchecked(i) };
        i += 1;
    }
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "neon")]
unsafe fn axpy_f32_neon(dst: &mut [f32], src: &[f32], weight: f32) {
    use std::arch::aarch64::{vdupq_n_f32, vfmaq_f32, vld1q_f32, vst1q_f32};
    let n = dst.len();
    let vw = vdupq_n_f32(weight);
    let mut i = 0;
    while i + 8 <= n {
        // SAFETY: i + 8 <= n == dst.len() == src.len()
        unsafe {
            let d0 = vfmaq_f32(
                vld1q_f32(dst.as_ptr().add(i)),
                vld1q_f32(src.as_ptr().add(i)),
                vw,
            );
            let d1 = vfmaq_f32(
                vld1q_f32(dst.as_ptr().add(i + 4)),
                vld1q_f32(src.as_ptr().add(i + 4)),
                vw,
            );
            vst1q_f32(dst.as_mut_ptr().add(i), d0);
            vst1q_f32(dst.as_mut_ptr().add(i + 4), d1);
        }
        i += 8;
    }
    while i < n {
        // SAFETY: i < n
        unsafe { *dst.get_unchecked_mut(i) += weight * *src.get_unchecked(i) };
        i += 1;
    }
}
