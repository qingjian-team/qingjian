//! 快路径的因果自注意力：增量 Prefill 与单步解码。

use rayon::prelude::{IntoParallelIterator, ParallelIterator};

use super::ops::{axpy_f32, dot_f32};

/// 增量 Prefill 因果自注意力：
/// - `prefix_k/v` 按固定步幅 `[h, max_prefix, d]` 存放，`0..lcp` 保留历史缓存；
/// - 仅将 `new_t` 个新增 token 写入 `lcp..lcp+new_t`，并在 `new_t >= 4` 时跨头并行计算注意力。
#[allow(clippy::too_many_arguments)]
pub(super) fn prefill_attention_incremental(
    qkv: &[f32],
    lcp: usize,
    new_t: usize,
    max_prefix: usize,
    h: usize,
    d: usize,
    scale: f32,
    prefix_k: &mut [f32],
    prefix_v: &mut [f32],
    out: &mut [f32],
) {
    let c = h * d;
    let stride = 3 * c;
    let head_stride = max_prefix * d;

    // 写入新增段 K/V 到 [h, lcp..lcp+new_t, d]
    for ti in 0..new_t {
        let base = ti * stride;
        let pos = lcp + ti;
        for hi in 0..h {
            let dst_off = hi * head_stride + pos * d;
            let k_src = base + c + hi * d;
            let v_src = base + 2 * c + hi * d;
            prefix_k[dst_off..dst_off + d].copy_from_slice(&qkv[k_src..k_src + d]);
            prefix_v[dst_off..dst_off + d].copy_from_slice(&qkv[v_src..v_src + d]);
        }
    }

    let total_t = lcp + new_t;
    if new_t >= 8 {
        // 多头并行计算每个头的 [new_t, d] 输出再回填到 [new_t, c]
        let head_outs: Vec<Vec<f32>> = (0..h)
            .into_par_iter()
            .map(|hi| {
                let k_head = &prefix_k[hi * head_stride..(hi + 1) * head_stride];
                let v_head = &prefix_v[hi * head_stride..(hi + 1) * head_stride];
                let mut scores = vec![0.0f32; total_t];
                let mut h_out = vec![0.0f32; new_t * d];
                for qi in 0..new_t {
                    let pos = lcp + qi;
                    let q = &qkv[qi * stride + hi * d..qi * stride + (hi + 1) * d];
                    let mut max_s = f32::NEG_INFINITY;
                    for kj in 0..=pos {
                        let s = dot_f32(q, &k_head[kj * d..(kj + 1) * d]) * scale;
                        scores[kj] = s;
                        if s > max_s {
                            max_s = s;
                        }
                    }
                    let mut sum = 0.0f32;
                    for s in &mut scores[..=pos] {
                        let e = (*s - max_s).exp();
                        *s = e;
                        sum += e;
                    }
                    let inv_sum = 1.0 / sum;
                    let dst = &mut h_out[qi * d..(qi + 1) * d];
                    for (kj, &w) in scores[..=pos].iter().enumerate() {
                        axpy_f32(dst, &v_head[kj * d..(kj + 1) * d], w * inv_sum);
                    }
                }
                h_out
            })
            .collect();
        for (hi, h_out) in head_outs.iter().enumerate() {
            for qi in 0..new_t {
                out[qi * c + hi * d..qi * c + (hi + 1) * d]
                    .copy_from_slice(&h_out[qi * d..(qi + 1) * d]);
            }
        }
        return;
    }

    let mut stack_scores = [0.0f32; 256];
    let mut heap_scores = Vec::new();
    let scores: &mut [f32] = if total_t <= stack_scores.len() {
        &mut stack_scores[..total_t]
    } else {
        heap_scores.resize(total_t, 0.0);
        &mut heap_scores[..total_t]
    };

    for hi in 0..h {
        let k_head = &prefix_k[hi * head_stride..(hi + 1) * head_stride];
        let v_head = &prefix_v[hi * head_stride..(hi + 1) * head_stride];
        for qi in 0..new_t {
            let pos = lcp + qi;
            let q = &qkv[qi * stride + hi * d..qi * stride + (hi + 1) * d];
            let mut max_s = f32::NEG_INFINITY;
            for kj in 0..=pos {
                let s = dot_f32(q, &k_head[kj * d..(kj + 1) * d]) * scale;
                scores[kj] = s;
                if s > max_s {
                    max_s = s;
                }
            }
            let mut sum = 0.0f32;
            for s in &mut scores[..=pos] {
                let e = (*s - max_s).exp();
                *s = e;
                sum += e;
            }
            let inv_sum = 1.0 / sum;
            let dst = &mut out[qi * c + hi * d..qi * c + (hi + 1) * d];
            dst.fill(0.0);
            for (kj, &w) in scores[..=pos].iter().enumerate() {
                axpy_f32(dst, &v_head[kj * d..(kj + 1) * d], w * inv_sum);
            }
        }
    }
}

/// 单步解码多头注意力：固定步幅只读前缀 `prefix_k/v` + 本束 `dec_k/v[0..=step_idx]`。
#[allow(clippy::too_many_arguments)]
pub(super) fn decode_attention(
    qkv: &[f32],
    width: usize,
    h: usize,
    d: usize,
    max_prefix: usize,
    pre_len: usize,
    step_idx: usize,
    max_steps: usize,
    scale: f32,
    prefix_k: &[f32],
    prefix_v: &[f32],
    dec_k: &mut [f32],
    dec_v: &mut [f32],
    out: &mut [f32],
) {
    let c = h * d;
    let stride = 3 * c;
    let total_len = pre_len + step_idx + 1;
    let pre_head_stride = max_prefix * d;
    let dec_head_stride = max_steps * d;
    let beam_stride = h * dec_head_stride;

    let mut stack_scores = [0.0f32; 256];
    let mut heap_scores = Vec::new();
    let scores: &mut [f32] = if total_len <= stack_scores.len() {
        &mut stack_scores[..total_len]
    } else {
        heap_scores.resize(total_len, 0.0);
        &mut heap_scores[..total_len]
    };

    for bi in 0..width {
        let base = bi * stride;
        for hi in 0..h {
            let q = &qkv[base + hi * d..base + (hi + 1) * d];
            let k_new = &qkv[base + c + hi * d..base + c + (hi + 1) * d];
            let v_new = &qkv[base + 2 * c + hi * d..base + 2 * c + (hi + 1) * d];

            let dec_head_off = bi * beam_stride + hi * dec_head_stride;
            let new_off = dec_head_off + step_idx * d;
            dec_k[new_off..new_off + d].copy_from_slice(k_new);
            dec_v[new_off..new_off + d].copy_from_slice(v_new);

            let pre_k_head = &prefix_k[hi * pre_head_stride..hi * pre_head_stride + pre_len * d];
            let pre_v_head = &prefix_v[hi * pre_head_stride..hi * pre_head_stride + pre_len * d];
            let dec_k_head = &dec_k[dec_head_off..dec_head_off + (step_idx + 1) * d];
            let dec_v_head = &dec_v[dec_head_off..dec_head_off + (step_idx + 1) * d];

            let mut max_s = f32::NEG_INFINITY;
            for j in 0..pre_len {
                let s = dot_f32(q, &pre_k_head[j * d..(j + 1) * d]) * scale;
                scores[j] = s;
                if s > max_s {
                    max_s = s;
                }
            }
            for j in 0..=step_idx {
                let s = dot_f32(q, &dec_k_head[j * d..(j + 1) * d]) * scale;
                scores[pre_len + j] = s;
                if s > max_s {
                    max_s = s;
                }
            }
            let mut sum = 0.0f32;
            for s in scores.iter_mut() {
                let e = (*s - max_s).exp();
                *s = e;
                sum += e;
            }
            let inv_sum = 1.0 / sum;
            let dst = &mut out[bi * c + hi * d..bi * c + (hi + 1) * d];
            dst.fill(0.0);
            for j in 0..pre_len {
                axpy_f32(dst, &pre_v_head[j * d..(j + 1) * d], scores[j] * inv_sum);
            }
            for j in 0..=step_idx {
                axpy_f32(
                    dst,
                    &dec_v_head[j * d..(j + 1) * d],
                    scores[pre_len + j] * inv_sum,
                );
            }
        }
    }
}
