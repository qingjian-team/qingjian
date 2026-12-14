//! Q8 矩阵乘的 ARM64 内核：有 dotprod 走 `vdotq_s32`，没有时退回 NEON 乘加。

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
            let scales = vmulq_f32(vld1q_f32(ws.as_ptr().add(b)), vld1q_f32(xs.as_ptr().add(b)));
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

pub(super) fn dot_q8_4x1_neon(w: [&[i8]; 4], ws: [&[f32]; 4], x: &[i8], xs: &[f32]) -> [f32; 4] {
    [
        dot_q8_neon(w[0], ws[0], x, xs),
        dot_q8_neon(w[1], ws[1], x, xs),
        dot_q8_neon(w[2], ws[2], x, xs),
        dot_q8_neon(w[3], ws[3], x, xs),
    ]
}

pub(super) fn dot_q8_1x4_neon(w: &[i8], ws: &[f32], x: [&[i8]; 4], xs: [&[f32]; 4]) -> [f32; 4] {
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
