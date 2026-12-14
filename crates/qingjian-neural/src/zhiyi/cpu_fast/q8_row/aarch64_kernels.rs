//! 按行 int8 矩阵乘的 ARM64 内核：i8mm 分块与 dotprod 点积、NEON 激活量化。

use std::arch::aarch64::{
    int8x16_t, int32x4_t, vabsq_f32, vaddvq_s32, vcombine_s8, vcombine_s16, vcvtnq_s32_f32,
    vdotq_s32, vdupq_n_f32, vdupq_n_s8, vdupq_n_s32, vld1q_f32, vld1q_s8, vmaxq_f32, vmaxq_s8,
    vmaxvq_f32, vminq_s8, vmulq_f32, vqmovn_s16, vqmovn_s32, vst1q_s8, vst1q_s32,
};

use rayon::prelude::{IntoParallelIterator, ParallelIterator};

use super::{Q8RowMatrix, QuantScratch, SendMutPtr};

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
pub(super) unsafe fn tile_8x8_i8mm(wps: [&[i8]; 4], xps: [&[i8]; 4], cols: usize) -> [[i32; 8]; 8] {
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
pub(super) unsafe fn tile_8x4_i8mm(wps: [&[i8]; 4], xps: [&[i8]; 2], cols: usize) -> [[i32; 4]; 8] {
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
pub(super) unsafe fn tile_4x4_dotprod(w: [&[i8]; 4], x: [&[i8]; 4], cols: usize) -> [[i32; 4]; 4] {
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

impl Q8RowMatrix {
    pub(super) fn matmul_i8mm(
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
                    let tile = unsafe { tile_8x8_i8mm(wps, xps, cols) };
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
                    let tile = unsafe { tile_8x4_i8mm(wps, xps, cols) };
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
                    let tile = unsafe { tile_8x2_i8mm(wps, xp0, cols) };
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
                    let tile = unsafe { tile_2x2_i8mm(wp0, xp0, cols) };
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

    pub(super) fn matmul_dotprod(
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
                    let tile = unsafe { tile_4x4_dotprod(w_rows, x_rows, cols) };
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
                    let acc = unsafe { dot_4x1_dotprod(w_rows, x_row, cols) };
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
                    let acc = unsafe { dot_1x1_dotprod(w_row, x_row, cols) };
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
