//! 整句束搜索：每步只许写读得出接下来那几个音节的词元，全部音节写完才许结尾。

use std::collections::HashMap;

use candle_core::safetensors::MmapedSafetensors;

use super::super::ops::{MmapTable, fast_exp_neg};
use super::vocab::AllowedChars;
use super::{DecoderCpu, DecoderScratch, MemoryKv};
use crate::NeuralError;

/// 写完至少两句后，没写完的落后最好那句这么多（nat）就不再往下写。
/// 留得比最终要的宽：后面还有选词模型重排，次优的几句也要给它看。
const DONE_PRUNE_GAP: f64 = 9.0;

/// 没写完的落后当前最好的这么多（nat）就剪掉，少算几行。
const OPEN_PRUNE_GAP: f64 = 10.0;

/// 归一化时跳过落后最大值这么多的项：`exp(-24)` 加起来到不了 `1e-6`。
const SOFTMAX_EXP_CUTOFF: f32 = -24.0;

struct Beam {
    score: f64,

    /// 写了的词元，`ComposeVocab::tokens` 的下标。
    tokens: Vec<u32>,

    /// 写完了几个音节。
    written: usize,

    /// 上一步里接的那条。
    parent: usize,
}

impl DecoderCpu {
    /// 给 `slot_units` 这串音节写整句，返回最多 `k` 条 `(文本, log 概率)`，最好的在前。
    /// `slot_states` 是每个音节加结尾在编码器里的状态（[`Self::project_slots`]）。
    #[allow(clippy::too_many_arguments)]
    pub fn compose(
        &self,
        st: &MmapedSafetensors,
        tok_emb: &MmapTable,
        mem_kv: &MemoryKv,
        slot_states: &[f32],
        slot_units: &[u32],
        k: usize,
        beam_width: usize,
        scratch: &mut DecoderScratch,
    ) -> Result<Vec<(String, f64)>, NeuralError> {
        let allowed: Vec<AllowedChars> =
            slot_units.iter().map(|&u| self.vocab.allowed(u)).collect();
        if k == 0 || beam_width == 0 || allowed.iter().any(|a| a.list.is_empty()) {
            return Ok(Vec::new());
        }
        scratch.reset_kv(
            self.layers.len(),
            beam_width,
            self.heads,
            self.max_steps,
            self.head_dim,
        );

        let slots = slot_units.len();
        let columns = self.vocab.tokens.len();
        let mut beams = vec![Beam {
            score: 0.0,
            tokens: Vec::new(),
            written: 0,
            parent: 0,
        }];
        // 同一句能切成不同的词元写出来，概率加在一起
        let mut done: HashMap<String, f64> = HashMap::new();
        let mut best_done = f64::NEG_INFINITY;

        for step in 0..self.max_steps {
            if beams.is_empty() {
                break;
            }
            let prev: Vec<u32> = beams
                .iter()
                .map(|b| {
                    b.tokens
                        .last()
                        .map_or(0, |&t| self.vocab.tokens[t as usize].id)
                })
                .collect();
            let parents: Vec<usize> = beams.iter().map(|b| b.parent).collect();
            let next_slots: Vec<usize> = beams.iter().map(|b| b.written).collect();
            self.step(
                st,
                tok_emb,
                mem_kv,
                step,
                &prev,
                &parents,
                slot_states,
                &next_slots,
                scratch,
            )?;

            let mut open: Vec<Beam> = Vec::with_capacity(beams.len() * beam_width);
            for (index, beam) in beams.iter().enumerate() {
                let row = &scratch.logits[index * columns..(index + 1) * columns];
                let log_z = log_sum_exp(row);
                if beam.written == slots {
                    let text: String = beam
                        .tokens
                        .iter()
                        .map(|&t| self.vocab.tokens[t as usize].text.as_str())
                        .collect();
                    let score = beam.score + f64::from(row[self.vocab.end]) - log_z;
                    let total = done
                        .entry(text)
                        .and_modify(|old| *old = log_add_exp(*old, score))
                        .or_insert(score);
                    best_done = best_done.max(*total);
                    continue;
                }
                let mut next = self.continuations(&allowed[beam.written..], row, log_z);
                next.truncate(beam_width);
                open.extend(next.into_iter().map(|(token, log_p)| {
                    let mut tokens = beam.tokens.clone();
                    tokens.push(token);
                    Beam {
                        score: beam.score + log_p,
                        tokens,
                        written: beam.written + self.vocab.tokens[token as usize].chars.len(),
                        parent: index,
                    }
                }));
            }

            open.sort_by(|a, b| b.score.total_cmp(&a.score));
            open.truncate(beam_width);
            if let Some(best_open) = open.first().map(|b| b.score) {
                let mut floor = best_open - OPEN_PRUNE_GAP;
                if done.len() >= 2 {
                    floor = floor.max(best_done - DONE_PRUNE_GAP);
                }
                open.retain(|b| b.score >= floor);
            }
            // 已经有 k 句，没写完的再往下只会更低
            if done.len() >= k {
                let mut scores: Vec<f64> = done.values().copied().collect();
                scores.sort_by(|a, b| b.total_cmp(a));
                if open.first().is_none_or(|b| b.score < scores[k - 1]) {
                    break;
                }
            }
            beams = open;
        }

        let mut out: Vec<(String, f64)> = done.into_iter().collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        out.truncate(k);
        Ok(out)
    }

    /// 剩下的音节 `allowed` 能接哪些词元及其 log 概率，最可能的在前。
    fn continuations(&self, allowed: &[AllowedChars], row: &[f32], log_z: f64) -> Vec<(u32, f64)> {
        let mut found: Vec<(u32, f64)> = Vec::new();
        for &first in &allowed[0].list {
            for &token in &self.vocab.by_first_char[first as usize] {
                let chars = &self.vocab.tokens[token as usize].chars;
                let fits = chars.len() <= allowed.len()
                    && chars
                        .iter()
                        .zip(allowed)
                        .all(|(&c, slot)| slot.mask[c as usize]);
                if fits {
                    found.push((token, f64::from(row[token as usize]) - log_z));
                }
            }
        }
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        found
    }
}

fn log_sum_exp(row: &[f32]) -> f64 {
    let max = row.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let sum: f32 = row
        .iter()
        .map(|&v| v - max)
        .filter(|&d| d > SOFTMAX_EXP_CUTOFF)
        .map(fast_exp_neg)
        .sum();
    f64::from(max) + f64::from(sum).ln()
}

fn log_add_exp(a: f64, b: f64) -> f64 {
    let max = a.max(b);
    max + ((a - max).exp() + (b - max).exp()).ln()
}
