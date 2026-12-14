//! 从原始 logits 直接挑 Top-K 与算目标 token 的 log_softmax（阈值裁剪 `logsumexp`）。

use super::BeamTopK;
use crate::hanzhang::vocab::EOS;

/// 计算单行原始 logits 中目标 token 的 log_softmax（与 `extract_top_k_from_logits` 同阈值裁剪）。
pub(super) fn log_prob_of_token(row: &[f32], target: u32) -> f64 {
    let mut max_v = f32::NEG_INFINITY;
    for &v in row {
        if v > max_v {
            max_v = v;
        }
    }
    let threshold = max_v - 18.0;
    let mut sum = 0.0f32;
    for &v in row {
        if v > threshold {
            sum += (v - max_v).exp();
        }
    }
    let lse = max_v + sum.ln();
    row.get(target as usize)
        .map_or(f64::NEG_INFINITY, |&v| f64::from(v - lse))
}

/// 在行剪枝后的 logits 子集 `row`（与升序 `union_rows` 一一对应）上，仅对本束升序子集 `allowed`
/// 计算精确受约束 `log_softmax` 并挑出 Top-K 与 `EOS` log-prob（双指针线性扫描，O(|union_rows|)）。
pub(super) fn extract_top_k_from_subset(
    row: &[f32],
    union_rows: &[u32],
    allowed: &[u32],
    k: usize,
) -> BeamTopK {
    let mut max_v = f32::NEG_INFINITY;
    let mut ui = 0;
    let mut ai = 0;
    while ui < union_rows.len() && ai < allowed.len() {
        let u = union_rows[ui];
        let a = allowed[ai];
        if u == a {
            let v = row[ui];
            if v > max_v {
                max_v = v;
            }
            ui += 1;
            ai += 1;
        } else if u < a {
            ui += 1;
        } else {
            ai += 1;
        }
    }
    if !max_v.is_finite() {
        return BeamTopK {
            top: Vec::new(),
            eos_lp: f32::NEG_INFINITY,
        };
    }

    let threshold = max_v - 18.0;
    let mut sum = 0.0f32;
    let mut eos_logit = f32::NEG_INFINITY;
    let mut best: Vec<(u32, f32)> = Vec::with_capacity(k + 1);
    ui = 0;
    ai = 0;
    while ui < union_rows.len() && ai < allowed.len() {
        let u = union_rows[ui];
        let a = allowed[ai];
        if u == a {
            let v = row[ui];
            if v > threshold {
                sum += (v - max_v).exp();
            }
            if u == EOS {
                eos_logit = v;
            }
            if best.len() < k {
                best.push((u, v));
                if best.len() == k {
                    best.sort_by(|x, y| y.1.total_cmp(&x.1));
                }
            } else if v > best[k - 1].1 {
                best[k - 1] = (u, v);
                best.sort_by(|x, y| y.1.total_cmp(&x.1));
            }
            ui += 1;
            ai += 1;
        } else if u < a {
            ui += 1;
        } else {
            ai += 1;
        }
    }
    if best.len() < k {
        best.sort_by(|x, y| y.1.total_cmp(&x.1));
    }
    let lse = max_v + sum.ln();
    for (_, score) in &mut best {
        *score -= lse;
    }
    let eos_lp = if eos_logit.is_finite() {
        eos_logit - lse
    } else {
        f32::NEG_INFINITY
    };
    BeamTopK { top: best, eos_lp }
}

/// 在行剪枝后的子集 `row` 上，按本位置合法子集 `allowed` 计算 `target` 的受约束 log_softmax。
pub(super) fn log_prob_of_token_subset(
    row: &[f32],
    union_rows: &[u32],
    allowed: &[u32],
    target: u32,
) -> f64 {
    let mut max_v = f32::NEG_INFINITY;
    let mut target_v = f32::NEG_INFINITY;
    let mut ui = 0;
    let mut ai = 0;
    while ui < union_rows.len() && ai < allowed.len() {
        let u = union_rows[ui];
        let a = allowed[ai];
        if u == a {
            let v = row[ui];
            if v > max_v {
                max_v = v;
            }
            if u == target {
                target_v = v;
            }
            ui += 1;
            ai += 1;
        } else if u < a {
            ui += 1;
        } else {
            ai += 1;
        }
    }
    if !target_v.is_finite() || !max_v.is_finite() {
        return f64::NEG_INFINITY;
    }
    let threshold = max_v - 18.0;
    let mut sum = 0.0f32;
    ui = 0;
    ai = 0;
    while ui < union_rows.len() && ai < allowed.len() {
        let u = union_rows[ui];
        let a = allowed[ai];
        if u == a {
            let v = row[ui];
            if v > threshold {
                sum += (v - max_v).exp();
            }
            ui += 1;
            ai += 1;
        } else if u < a {
            ui += 1;
        } else {
            ai += 1;
        }
    }
    let lse = max_v + sum.ln();
    f64::from(target_v - lse)
}

/// 在单行原始 logits 上直接计算 `lse`（跳过 `< max - 18.0` 的极小项，`exp(-18) ≈ 1.5e-8`）
/// 并挑出前 `k` 个合法 token 的 log-prob（仅对胜出的 `k` 个减 `lse`，避免写回整行）。
pub(super) fn extract_top_k_from_logits(
    row: &mut [f32],
    k: usize,
    forbidden: &[u32],
    block_eos: bool,
) -> BeamTopK {
    let mut max_v = f32::NEG_INFINITY;
    for &v in row.iter() {
        if v > max_v {
            max_v = v;
        }
    }
    let threshold = max_v - 18.0;
    let mut sum = 0.0f32;
    for &v in row.iter() {
        if v > threshold {
            sum += (v - max_v).exp();
        }
    }
    let lse = max_v + sum.ln();
    let eos_lp = row
        .get(EOS as usize)
        .map_or(f32::NEG_INFINITY, |&v| v - lse);

    for &tok in forbidden {
        if let Some(slot) = row.get_mut(tok as usize) {
            *slot = f32::NEG_INFINITY;
        }
    }
    if block_eos && let Some(slot) = row.get_mut(EOS as usize) {
        *slot = f32::NEG_INFINITY;
    }

    let mut best: Vec<(u32, f32)> = Vec::with_capacity(k + 1);
    for (token, &logit) in row.iter().enumerate() {
        if best.len() < k {
            best.push((token as u32, logit));
            if best.len() == k {
                best.sort_by(|a, b| b.1.total_cmp(&a.1));
            }
        } else if logit > best[k - 1].1 {
            best[k - 1] = (token as u32, logit);
            best.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
    }
    if best.len() < k {
        best.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    for (_, score) in &mut best {
        *score -= lse;
    }
    BeamTopK { top: best, eos_lp }
}
