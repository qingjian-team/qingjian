//! 通变使用训练时的输入协议做按键到汉字的束搜索。

use candle_core::Tensor;
use qingjian_core::sentence::GenerationMode;

use super::CharLm;
use super::config::ModelConfig;
use super::phonetics::{BeamConstraintState, InputConstraint, PhoneticIndex};
use super::vocab::{EOS, UNK, Vocab};
use crate::NeuralError;

/// 一条候选。
#[derive(Debug, Clone)]
pub struct Candidate {
    pub text: String,

    /// 生成这段汉字的 log 概率之和（越接近 0 越好）。
    pub score: f64,
}

/// P2C 解码器：借用已加载的模型与字表。
pub struct P2c<'a> {
    model: &'a CharLm,
    vocab: &'a Vocab,
    forbidden: Vec<u32>,
}

impl<'a> P2c<'a> {
    /// 字表里没有 `<sep>`（是字级 LM 的模型）就返回 `None`。
    pub fn new(model: &'a CharLm, vocab: &'a Vocab) -> Option<Self> {
        let sep = vocab.sep()?;
        let mut forbidden = vec![0, UNK, sep];
        forbidden.extend(
            [
                "<ctx>",
                "<right>",
                "<input:full>",
                "<input:partial>",
                "<input:abbreviated>",
                "<input:typo>",
            ]
            .into_iter()
            .filter_map(|token| vocab.special(token)),
        );
        Some(Self {
            model,
            vocab,
            forbidden,
        })
    }

    /// 拼音键 → 前 `beam` 条候选，按分数降序。`max_chars` 是生成长度上限。
    pub fn convert(
        &self,
        keys: &str,
        beam: usize,
        max_chars: usize,
    ) -> Result<Vec<Candidate>, NeuralError> {
        self.convert_with_context(keys, "", beam, max_chars)
    }

    /// 新版通变用光标左侧文本；不带 `input_spec` 的旧版权重只按按键解码。
    pub fn convert_with_context(
        &self,
        keys: &str,
        context: &str,
        beam: usize,
        max_chars: usize,
    ) -> Result<Vec<Candidate>, NeuralError> {
        self.convert_with_mode(keys, context, GenerationMode::Full, beam, max_chars)
    }

    /// 新版通变同时使用光标左侧文本与输入任务模式（`<input:full/partial/abbreviated/typo>`）。
    pub fn convert_with_mode(
        &self,
        keys: &str,
        context: &str,
        mode: GenerationMode,
        beam: usize,
        max_chars: usize,
    ) -> Result<Vec<Candidate>, NeuralError> {
        self.convert_with_mode_constrained(keys, context, mode, beam, max_chars, None)
    }

    /// 带可选端侧字音约束与 `head` 行剪枝的束搜索；若约束下无合法终结候选则自动回退到无约束解码。
    pub(super) fn convert_with_mode_constrained(
        &self,
        keys: &str,
        context: &str,
        mode: GenerationMode,
        beam: usize,
        max_chars: usize,
        phonetics: Option<&PhoneticIndex>,
    ) -> Result<Vec<Candidate>, NeuralError> {
        let beam = beam.max(1).min(self.vocab.len());
        let config = self.model.config();
        let strict = config.input_spec.uses_context() || config.input_spec.input_modes;
        // 严格协议下按输入键长收紧生成上限（保留 2 字符余量给英文词间空格），为短输入腾出更多左文预算
        let max_chars = if strict {
            max_chars.min(keys.len().saturating_add(2)).max(1)
        } else {
            max_chars
        };
        let prefix = p2c_prefix_with_mode(self.vocab, config, keys, context, mode, max_chars)?;
        let forbidden: &[u32] = if strict { &self.forbidden } else { &[] };

        let constraint = phonetics.and_then(|idx| InputConstraint::new(idx, keys, mode));
        let first_allowed_vec: Option<Vec<u32>> = constraint
            .as_ref()
            .map(|c| c.allowed_tokens(&BeamConstraintState::initial(), forbidden, strict));
        let active_constraint = if first_allowed_vec.as_ref().is_some_and(|v| !v.is_empty()) {
            constraint
        } else {
            None
        };
        let first_allowed_slice = active_constraint.as_ref().and(first_allowed_vec.as_deref());

        let mut done: Vec<(f64, Vec<u32>)> = Vec::new();
        let mut beams: Vec<(f64, Vec<u32>)> = vec![(0.0, Vec::new())];

        if let Some((fast_done, fast_beams)) = self.model.run_fast_beam(
            &prefix,
            beam,
            max_chars + usize::from(strict),
            first_allowed_slice,
            forbidden,
            strict,
            |session, first_top| {
                let mut done: Vec<(f64, Vec<u32>)> = Vec::new();
                let mut beams: Vec<(f64, Vec<u32>)> = vec![(0.0, Vec::new())];
                let mut states: Vec<BeamConstraintState> = vec![BeamConstraintState::initial()];
                let mut step_tops = vec![first_top];

                for step in 0..(max_chars + usize::from(strict)) {
                    if strict && step == max_chars {
                        for (i, (item, (score, text))) in step_tops.iter().zip(&beams).enumerate() {
                            let can_end = active_constraint
                                .as_ref()
                                .is_none_or(|c| states[i].can_finish(c.keys_len()));
                            if can_end && item.eos_lp.is_finite() {
                                done.push((score + f64::from(item.eos_lp), text.clone()));
                            }
                        }
                        break;
                    }
                    let mut pool: Vec<(f64, usize, u32)> = Vec::new();
                    for (index, (item, (score, _))) in step_tops.iter().zip(&beams).enumerate() {
                        for &(token, lp) in &item.top {
                            pool.push((score + f64::from(lp), index, token));
                        }
                    }
                    pool.sort_by(|a, b| b.0.total_cmp(&a.0));

                    let mut next: Vec<(f64, Vec<u32>)> = Vec::new();
                    let mut next_states: Vec<BeamConstraintState> = Vec::new();
                    let mut next_allowed: Vec<Vec<u32>> = Vec::new();
                    let mut order: Vec<u32> = Vec::new();
                    let mut tokens: Vec<u32> = Vec::new();
                    for (score, index, token) in pool {
                        if token == EOS {
                            let can_end = active_constraint
                                .as_ref()
                                .is_none_or(|c| states[index].can_finish(c.keys_len()));
                            if can_end {
                                done.push((score, beams[index].1.clone()));
                            }
                            continue;
                        }
                        if next.len() >= beam {
                            continue;
                        }
                        if let Some(c) = active_constraint.as_ref() {
                            let Some(ns) = c.advance(&states[index], token) else {
                                continue;
                            };
                            let allowed = c.allowed_tokens(&ns, forbidden, false);
                            if allowed.is_empty() {
                                continue;
                            }
                            next_states.push(ns);
                            next_allowed.push(allowed);
                        }
                        let mut text = beams[index].1.clone();
                        text.push(token);
                        next.push((score, text));
                        order.push(index as u32);
                        tokens.push(token);
                    }
                    let finished = if strict {
                        done.sort_by(|a, b| b.0.total_cmp(&a.0));
                        done.get(beam - 1).is_some_and(|(score, _)| {
                            next.first().is_none_or(|(best, _)| score >= best)
                        })
                    } else {
                        done.len() >= beam
                    };
                    if next.is_empty() || finished {
                        beams = next;
                        break;
                    }

                    let allowed_opt = active_constraint.as_ref().map(|_| next_allowed.as_slice());
                    step_tops =
                        session.step_top_k(&order, &tokens, beam, allowed_opt, forbidden, false);
                    beams = next;
                    if active_constraint.is_some() {
                        states = next_states;
                    }
                }
                (done, beams)
            },
        ) {
            done = fast_done;
            beams = fast_beams;
        } else {
            let device = self.model.device();
            let (mut log_probs, mut grown) = self.model.prefill_step(&prefix)?;

            for step in 0..(max_chars + usize::from(strict)) {
                let mut rows = log_probs.to_vec2::<f32>()?;
                if strict && step == max_chars {
                    for (row, (score, text)) in rows.iter().zip(&beams) {
                        let terminal = row[EOS as usize];
                        if terminal.is_finite() {
                            done.push((score + f64::from(terminal), text.clone()));
                        }
                    }
                    break;
                }
                let mut pool: Vec<(f64, usize, u32)> = Vec::new();
                let block_eos = strict && step == 0;
                for (index, (row, (score, _))) in rows.iter_mut().zip(&beams).enumerate() {
                    if strict {
                        for &tok in &self.forbidden {
                            if let Some(slot) = row.get_mut(tok as usize) {
                                *slot = f32::NEG_INFINITY;
                            }
                        }
                        if block_eos && let Some(slot) = row.get_mut(EOS as usize) {
                            *slot = f32::NEG_INFINITY;
                        }
                    }
                    for (token, lp) in top_k(row, beam) {
                        pool.push((score + f64::from(lp), index, token));
                    }
                }
                pool.sort_by(|a, b| b.0.total_cmp(&a.0));

                let mut next: Vec<(f64, Vec<u32>)> = Vec::new();
                let mut order: Vec<u32> = Vec::new();
                let mut tokens: Vec<u32> = Vec::new();
                for (score, index, token) in pool {
                    if token == EOS {
                        done.push((score, beams[index].1.clone()));
                        continue;
                    }
                    if next.len() >= beam {
                        continue;
                    }
                    let mut text = beams[index].1.clone();
                    text.push(token);
                    next.push((score, text));
                    order.push(index as u32);
                    tokens.push(token);
                }
                let finished = if strict {
                    done.sort_by(|a, b| b.0.total_cmp(&a.0));
                    done.get(beam - 1).is_some_and(|(score, _)| {
                        next.first().is_none_or(|(best, _)| score >= best)
                    })
                } else {
                    done.len() >= beam
                };
                if next.is_empty() || finished {
                    beams = next;
                    break;
                }

                let width = next.len();
                let picked = Tensor::from_vec(order, width, device)?;
                let cache = grown.select(&picked)?;
                let idx = Tensor::from_vec(tokens, (width, 1), device)?;
                let stepped = self.model.step(&cache, &idx)?;
                log_probs = stepped.0;
                grown = stepped.1;
                beams = next;
            }
        }

        // 没走到 <eos> 的也收进来，短拼音常常 beam 还没耗完就够了
        if !strict {
            done.extend(beams);
        }
        if done.is_empty() && active_constraint.is_some() {
            // 极端生僻读音在严格约束下无解时，回退无约束束搜索避免候选为空
            return self.convert_with_mode_constrained(keys, context, mode, beam, max_chars, None);
        }
        done.sort_by(|a, b| b.0.total_cmp(&a.0));

        let mut seen = Vec::new();
        let mut out = Vec::new();
        for (score, ids) in done {
            let text = self.vocab.decode(&ids);
            if text.is_empty() || seen.contains(&text) {
                continue;
            }
            seen.push(text.clone());
            out.push(Candidate { text, score });
            if out.len() >= beam {
                break;
            }
        }
        Ok(out)
    }
}

/// 一行 log 概率里最大的 `k` 个，返回 `(token, log 概率)`。
fn top_k(row: &[f32], k: usize) -> Vec<(u32, f32)> {
    let mut best: Vec<(u32, f32)> = Vec::with_capacity(k + 1);
    for (token, &lp) in row.iter().enumerate() {
        if best.len() < k {
            best.push((token as u32, lp));
            if best.len() == k {
                best.sort_by(|a, b| b.1.total_cmp(&a.1));
            }
        } else if lp > best[k - 1].1 {
            best[k - 1] = (token as u32, lp);
            best.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
    }
    if best.len() < k {
        best.sort_by(|a, b| b.1.total_cmp(&a.1));
    }
    best
}

/// 构造与训练一致的前缀（默认 `<input:full>`），只在新版协议下规范按键与截取左文。
pub(super) fn p2c_prefix(
    vocab: &Vocab,
    config: &ModelConfig,
    keys: &str,
    history: &str,
    output_budget: usize,
) -> Result<Vec<u32>, NeuralError> {
    p2c_prefix_with_mode(
        vocab,
        config,
        keys,
        history,
        GenerationMode::Full,
        output_budget,
    )
}

/// 按指定输入任务模式构造前缀：`<eos> [左文 <ctx>] [<input:mode>] [按键] <sep>`。
pub(super) fn p2c_prefix_with_mode(
    vocab: &Vocab,
    config: &ModelConfig,
    keys: &str,
    history: &str,
    mode: GenerationMode,
    output_budget: usize,
) -> Result<Vec<u32>, NeuralError> {
    let spec = &config.input_spec;
    if spec.input_format.starts_with("p2c-")
        && !matches!(spec.input_format.as_str(), "p2c-v1" | "p2c-context-v1")
    {
        return Err(NeuralError::Corrupt("unsupported P2C input format"));
    }
    let keys = if spec.uses_context() || spec.input_modes {
        let normalized = keys.replace('\'', "").to_lowercase();
        let ids = vocab.encode(&normalized);
        if ids.is_empty() || ids.contains(&UNK) {
            return Err(NeuralError::Corrupt("invalid P2C keys"));
        }
        ids
    } else {
        vocab.encode(keys)
    };
    let sep = vocab
        .sep()
        .ok_or(NeuralError::Corrupt("missing P2C separator"))?;
    let overhead = 2 + usize::from(spec.uses_context()) + usize::from(spec.input_modes);
    let room = config
        .context
        .checked_sub(output_budget)
        .and_then(|limit| limit.checked_sub(keys.len() + overhead))
        .ok_or(NeuralError::Corrupt("P2C input exceeds model context"))?;
    let mut prefix = vec![EOS];
    if spec.uses_context() {
        let space = vocab.encode_char(' ');
        let mut left: Vec<_> = history
            .chars()
            .rev()
            .take(room.min(spec.context_chars))
            .map(|ch| {
                let id = vocab.encode_char(ch);
                if id == UNK { space } else { id }
            })
            .collect();
        left.reverse();
        prefix.extend(left);
        prefix.push(
            vocab
                .special("<ctx>")
                .ok_or(NeuralError::Corrupt("missing P2C context token"))?,
        );
    }
    if spec.input_modes {
        let mode_token = vocab
            .special(mode.token_name())
            .or_else(|| vocab.special("<input:full>"))
            .ok_or(NeuralError::Corrupt("missing P2C input mode token"))?;
        prefix.push(mode_token);
    }
    prefix.extend(keys);
    prefix.push(sep);
    Ok(prefix)
}

#[cfg(test)]
mod tests {
    use super::{GenerationMode, ModelConfig, Vocab, p2c_prefix, p2c_prefix_with_mode};
    use std::path::Path;

    #[test]
    fn builds_trained_prefix_and_preserves_legacy_keys() {
        let path = Path::new("fixture.json");
        let vocab = Vocab::from_json(
            r#"{"tokens":["<pad>","<unk>","<eos>","<sep>","<ctx>","<input:full>","<input:partial>","<input:abbreviated>","<input:typo>"," ","中","a","b","A","'"]}"#,
            path,
        ).unwrap();
        let config = ModelConfig::from_json(
            r#"{"vocab_size":15,"n_layer":1,"n_embd":8,"n_head":1,"context":10,"input_spec":{"input_format":"p2c-context-v1","context_chars":64,"input_modes":true}}"#,
            path,
        ).unwrap();
        assert_eq!(
            p2c_prefix(&vocab, &config, "A'b", "中🦀中", 2).unwrap(),
            [2, 9, 10, 4, 5, 11, 12, 3]
        );
        assert_eq!(
            p2c_prefix_with_mode(&vocab, &config, "ab", "", GenerationMode::Partial, 4).unwrap(),
            [2, 4, 6, 11, 12, 3]
        );
        assert_eq!(
            p2c_prefix_with_mode(&vocab, &config, "ab", "", GenerationMode::Abbreviated, 4)
                .unwrap(),
            [2, 4, 7, 11, 12, 3]
        );
        assert_eq!(
            p2c_prefix_with_mode(&vocab, &config, "ab", "", GenerationMode::Typo, 4).unwrap(),
            [2, 4, 8, 11, 12, 3]
        );
        assert!(p2c_prefix(&vocab, &config, "ab", "", 5).is_err());
        assert!(p2c_prefix(&vocab, &config, "ac", "", 2).is_err());
        let mut old = config;
        old.input_spec = Default::default();
        assert_eq!(
            p2c_prefix(&vocab, &old, "A'b", "中", 5).unwrap(),
            [2, 13, 14, 12, 3]
        );
    }
}
