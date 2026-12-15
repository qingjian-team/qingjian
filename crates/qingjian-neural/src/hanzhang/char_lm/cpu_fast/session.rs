//! 纯切片前向会话：Prefill、逐步挑 Top-K 与前缀之后的教师强制打分。

use rayon::prelude::{ParallelIterator, ParallelSliceMut};

use super::attention::{decode_attention, prefill_attention_incremental};
use super::kv_cache::SplitKvCache;
use super::ops::{add_inplace, gelu_erf_inplace, layer_norm_rows};
use super::top_k::{
    extract_top_k_from_logits, extract_top_k_from_subset, log_prob_of_token,
    log_prob_of_token_subset,
};
use super::workspace::Workspace;
use super::{BeamTopK, CpuFastWeights, FastBuffers, TailAllowed};
use crate::hanzhang::vocab::EOS;

/// 纯切片前向会话：持有拆分式 KV 缓存与工作区，Drop 时自动归还缓冲池并保留前缀 KV 供下次 LCP 复用。
pub(crate) struct FastBeamSession<'a> {
    weights: &'a CpuFastWeights,
    buffers: Option<FastBuffers>,
    /// 已写入解码 KV 的步数（`prefill` 后为 0，每调用一次 `step` 加 1）。
    dec_steps: usize,
}

impl Drop for FastBeamSession<'_> {
    fn drop(&mut self) {
        if let Some(buf) = self.buffers.take()
            && let Ok(mut guard) = self.weights.buffers.lock()
        {
            *guard = Some(buf);
        }
    }
}

impl<'a> FastBeamSession<'a> {
    /// 增量跑完整段前缀 `prefix`（复用与上次前缀的最长公共前缀 LCP），
    /// 并直接返回最后一位（`<sep>`）的 Top-K 与 EOS log-prob；
    /// 当 `allowed_rows` 非空时仅对合法 token 子集做 `head` 行剪枝投影。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::hanzhang::char_lm) fn prefill(
        weights: &'a CpuFastWeights,
        prefix: &[u32],
        max_beam: usize,
        max_steps: usize,
        k: usize,
        allowed_rows: Option<&[u32]>,
        forbidden: &[u32],
        block_eos: bool,
    ) -> (Self, BeamTopK) {
        let cfg = &weights.cfg;
        let c = cfg.n_embd;
        let h = cfg.n_head;
        let d = c / h;
        let t = prefix.len();
        let max_prefix = cfg.context.max(t);
        let vocab = cfg.vocab_size;

        let mut buf = weights
            .buffers
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .unwrap_or_else(|| FastBuffers {
                kv: SplitKvCache::new(cfg.n_layer, h, d, max_prefix, t, max_beam, max_steps.max(1)),
                ws: Workspace::new(t.max(max_beam), c, vocab),
                cached_prefix: Vec::new(),
            });
        let layout_changed =
            buf.kv
                .ensure_capacity(cfg.n_layer, h, d, max_prefix, t, max_beam, max_steps.max(1));
        if layout_changed {
            buf.cached_prefix.clear();
        }

        // 最长公共前缀（至少留最后 1 位，保证产出最后一位的 logits）
        let lcp = buf
            .cached_prefix
            .iter()
            .zip(prefix.iter())
            .take_while(|(a, b)| a == b)
            .count()
            .min(t - 1);
        let new_t = t - lcp;
        buf.ws.ensure_capacity(new_t.max(max_beam), c, vocab);

        let kv = &mut buf.kv;
        let ws = &mut buf.ws;

        // 1. 仅为新增段 prefix[lcp..t] 查词嵌入与位置嵌入
        for (idx, &tok) in prefix[lcp..t].iter().enumerate() {
            let pos_i = lcp + idx;
            let dst = &mut ws.x[idx * c..(idx + 1) * c];
            if (tok as usize) < weights.tok_emb.rows() {
                weights.tok_emb.row_into(tok as usize, dst);
            } else {
                dst.fill(0.0);
            }
            let pos = &weights.pos_emb[pos_i * c..(pos_i + 1) * c];
            for (v, &p) in dst.iter_mut().zip(pos) {
                *v += p;
            }
        }

        // 2. Transformer blocks（只跑 new_t 个新增 token）
        let scale = 1.0 / (d as f32).sqrt();
        for (layer, block) in weights.blocks.iter().enumerate() {
            layer_norm_rows(
                &ws.x[..new_t * c],
                new_t,
                c,
                &block.ln1.gamma,
                &block.ln1.beta,
                &mut ws.norm[..new_t * c],
            );
            block.qkv.forward_into(
                &ws.norm[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.qkv[..new_t * 3 * c],
            );

            prefill_attention_incremental(
                &ws.qkv[..new_t * 3 * c],
                lcp,
                new_t,
                max_prefix,
                h,
                d,
                scale,
                &mut kv.prefix_k[layer],
                &mut kv.prefix_v[layer],
                &mut ws.attn_out[..new_t * c],
            );

            block.attn_proj.forward_into(
                &ws.attn_out[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..new_t * c],
            );
            add_inplace(&mut ws.x[..new_t * c], &ws.proj[..new_t * c]);

            layer_norm_rows(
                &ws.x[..new_t * c],
                new_t,
                c,
                &block.ln2.gamma,
                &block.ln2.beta,
                &mut ws.norm[..new_t * c],
            );
            block.fc.forward_into(
                &ws.norm[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.fc[..new_t * 4 * c],
            );
            gelu_erf_inplace(&mut ws.fc[..new_t * 4 * c]);
            block.mlp_proj.forward_into(
                &ws.fc[..new_t * 4 * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..new_t * c],
            );
            add_inplace(&mut ws.x[..new_t * c], &ws.proj[..new_t * c]);
        }

        // 记录已缓存前缀供下次 LCP 复用
        buf.cached_prefix.clear();
        buf.cached_prefix.extend_from_slice(prefix);

        // 3. 只对最后 1 个 token 做 ln_f + head + 快速 Top-K
        let ws = &mut buf.ws;
        let last_in = &ws.x[(new_t - 1) * c..new_t * c];
        layer_norm_rows(
            last_in,
            1,
            c,
            &weights.ln_f.gamma,
            &weights.ln_f.beta,
            &mut ws.norm[..c],
        );
        let first_top = if let Some(rows) = allowed_rows.filter(|r| !r.is_empty()) {
            let u_len = rows.len();
            if ws.logits.len() < u_len {
                ws.logits.resize(u_len, 0.0);
            }
            let sub = &mut ws.logits[..u_len];
            weights
                .head
                .matmul_rows_into(&ws.norm[..c], 1, rows, &mut ws.xq, &mut ws.xs, sub);
            extract_top_k_from_subset(sub, rows, rows, k)
        } else {
            if ws.logits.len() < vocab {
                ws.logits.resize(vocab, 0.0);
            }
            let first_logits = &mut ws.logits[..vocab];
            weights
                .head
                .matmul_into(&ws.norm[..c], 1, None, &mut ws.xq, &mut ws.xs, first_logits);
            extract_top_k_from_logits(first_logits, k, forbidden, block_eos)
        };

        let session = Self {
            weights,
            buffers: Some(buf),
            dec_steps: 0,
        };
        (session, first_top)
    }

    /// 按 `order` 重排解码段 KV，向前推进一步 `tokens`（长度 = `width <= max_beam`），
    /// 直接在原始 logits 上提取每束的 Top-K 与 `<eos>` log-prob；
    /// 提供 `per_beam_allowed` 时仅对所有束允许 token 的并集计算 `head` 投影（输出层行剪枝）。
    #[allow(clippy::too_many_arguments)]
    pub fn step_top_k(
        &mut self,
        order: &[u32],
        tokens: &[u32],
        k: usize,
        per_beam_allowed: Option<&[Vec<u32>]>,
        forbidden: &[u32],
        block_eos: bool,
    ) -> Vec<BeamTopK> {
        let width = tokens.len();
        let buf = self.buffers.as_mut().expect("buffers present");
        let kv = &mut buf.kv;
        let ws = &mut buf.ws;
        debug_assert_eq!(order.len(), width);
        debug_assert!(width <= kv.max_beam);
        debug_assert!(self.dec_steps < kv.max_steps);

        kv.reorder(order, self.dec_steps);

        let cfg = &self.weights.cfg;
        let c = cfg.n_embd;
        let h = cfg.n_head;
        let d = c / h;
        let vocab = cfg.vocab_size;
        let pos_idx = kv.prefix_len + self.dec_steps;
        let pos = &self.weights.pos_emb[pos_idx * c..(pos_idx + 1) * c];

        // 1. Token + Position embedding
        for (bi, &tok) in tokens.iter().enumerate() {
            let dst = &mut ws.x[bi * c..(bi + 1) * c];
            if (tok as usize) < self.weights.tok_emb.rows() {
                self.weights.tok_emb.row_into(tok as usize, dst);
            } else {
                dst.fill(0.0);
            }
            for (v, &p) in dst.iter_mut().zip(pos) {
                *v += p;
            }
        }

        // 2. Transformer blocks
        let scale = 1.0 / (d as f32).sqrt();
        let step_idx = self.dec_steps;
        let pre_len = kv.prefix_len;
        let max_prefix = kv.max_prefix;
        let max_steps = kv.max_steps;

        for (layer, block) in self.weights.blocks.iter().enumerate() {
            layer_norm_rows(
                &ws.x[..width * c],
                width,
                c,
                &block.ln1.gamma,
                &block.ln1.beta,
                &mut ws.norm[..width * c],
            );
            block.qkv.forward_into(
                &ws.norm[..width * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.qkv[..width * 3 * c],
            );

            decode_attention(
                &ws.qkv[..width * 3 * c],
                width,
                h,
                d,
                max_prefix,
                pre_len,
                step_idx,
                max_steps,
                scale,
                &kv.prefix_k[layer],
                &kv.prefix_v[layer],
                &mut kv.dec_k[layer],
                &mut kv.dec_v[layer],
                &mut ws.attn_out[..width * c],
            );

            block.attn_proj.forward_into(
                &ws.attn_out[..width * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..width * c],
            );
            add_inplace(&mut ws.x[..width * c], &ws.proj[..width * c]);

            layer_norm_rows(
                &ws.x[..width * c],
                width,
                c,
                &block.ln2.gamma,
                &block.ln2.beta,
                &mut ws.norm[..width * c],
            );
            block.fc.forward_into(
                &ws.norm[..width * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.fc[..width * 4 * c],
            );
            gelu_erf_inplace(&mut ws.fc[..width * 4 * c]);
            block.mlp_proj.forward_into(
                &ws.fc[..width * 4 * c],
                width,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..width * c],
            );
            add_inplace(&mut ws.x[..width * c], &ws.proj[..width * c]);
        }

        self.dec_steps += 1;

        // 3. ln_f + head + 并行快速 Top-K（跳过 99% 无效 exp，不写回整行）
        layer_norm_rows(
            &ws.x[..width * c],
            width,
            c,
            &self.weights.ln_f.gamma,
            &self.weights.ln_f.beta,
            &mut ws.norm[..width * c],
        );
        if let Some(allowed_lists) = per_beam_allowed
            && allowed_lists.len() == width
            && allowed_lists.iter().all(|a| !a.is_empty())
        {
            let mut union_rows: Vec<u32> =
                Vec::with_capacity(allowed_lists.iter().map(Vec::len).sum::<usize>().min(vocab));
            for list in allowed_lists {
                union_rows.extend_from_slice(list);
            }
            union_rows.sort_unstable();
            union_rows.dedup();
            let u_len = union_rows.len();
            if ws.logits.len() < width * u_len {
                ws.logits.resize(width * u_len, 0.0);
            }
            let logits = &mut ws.logits[..width * u_len];
            self.weights.head.matmul_rows_into(
                &ws.norm[..width * c],
                width,
                &union_rows,
                &mut ws.xq,
                &mut ws.xs,
                logits,
            );
            return (0..width)
                .map(|bi| {
                    let row = &logits[bi * u_len..(bi + 1) * u_len];
                    extract_top_k_from_subset(row, &union_rows, &allowed_lists[bi], k)
                })
                .collect();
        }
        if ws.logits.len() < width * vocab {
            ws.logits.resize(width * vocab, 0.0);
        }
        let logits = &mut ws.logits[..width * vocab];
        self.weights.head.matmul_into(
            &ws.norm[..width * c],
            width,
            None,
            &mut ws.xq,
            &mut ws.xs,
            logits,
        );
        logits
            .par_chunks_mut(vocab)
            .map(|row| extract_top_k_from_logits(row, k, forbidden, block_eos))
            .collect()
    }

    /// 复用已缓存前缀 KV（100% LCP 命中时零前缀开销），教师强制计算每条 `tail` 的准确 log 概率：
    /// 输入为 `[prefix[last], tail[0], ...]`，目标为 `[tail[0], ..., tail[L-1]]`（`include_eos` 为真时再加 `<eos>`）。
    /// 与束搜索共用同一份 Q8 权重和数值口径，分值可直接对比融合。
    pub(in crate::hanzhang::char_lm) fn score_after_prefix(
        weights: &'a CpuFastWeights,
        prefix: &[u32],
        tails: &[&[u32]],
        include_eos: bool,
        per_tail_allowed: Option<&[TailAllowed]>,
    ) -> Vec<f64> {
        if tails.is_empty() || prefix.is_empty() {
            return Vec::new();
        }
        let cfg = &weights.cfg;
        let c = cfg.n_embd;
        let h = cfg.n_head;
        let d = c / h;
        let vocab = cfg.vocab_size;
        let stem_len = prefix.len() - 1;
        let sep_tok = prefix[stem_len];
        let max_tail = tails.iter().map(|t| t.len()).max().unwrap_or(0);
        let max_seq = max_tail + usize::from(include_eos);
        let max_prefix = cfg.context.max(stem_len + max_seq.max(1));

        let mut buf = weights
            .buffers
            .lock()
            .ok()
            .and_then(|mut g| g.take())
            .unwrap_or_else(|| FastBuffers {
                kv: SplitKvCache::new(cfg.n_layer, h, d, max_prefix, stem_len, 1, 1),
                ws: Workspace::new(stem_len.max(max_seq).max(1), c, vocab),
                cached_prefix: Vec::new(),
            });
        let layout_changed = buf
            .kv
            .ensure_capacity(cfg.n_layer, h, d, max_prefix, stem_len, 1, 1);
        if layout_changed {
            buf.cached_prefix.clear();
        }

        // 1. 先确保 prefix[..stem_len] 已在 prefix_k/v 中（紧跟束搜索调用时 lcp == stem_len，零计算）
        let stem = &prefix[..stem_len];
        let lcp = buf
            .cached_prefix
            .iter()
            .zip(stem.iter())
            .take_while(|(a, b)| a == b)
            .count();
        let scale = 1.0 / (d as f32).sqrt();
        if lcp < stem_len {
            let new_t = stem_len - lcp;
            buf.ws.ensure_capacity(new_t, c, vocab);
            Self::run_incremental_blocks(
                weights,
                &mut buf.kv,
                &mut buf.ws,
                &stem[lcp..stem_len],
                lcp,
                max_prefix,
                scale,
            );
            buf.cached_prefix.clear();
            buf.cached_prefix.extend_from_slice(stem);
        } else {
            // 保留 stem_len 以内的缓存，后面 [stem_len..] 将被逐条 tail 覆写
            buf.cached_prefix.truncate(stem_len);
        }

        // 2. 逐条 tail 在只读 stem KV 后跑一次因果前向（m = tail.len() + include_eos）
        let mut results = Vec::with_capacity(tails.len());
        let mut seq_tokens: Vec<u32> = Vec::with_capacity(max_seq);
        for (tail_idx, tail) in tails.iter().enumerate() {
            if tail.is_empty() && !include_eos {
                results.push(0.0);
                continue;
            }
            seq_tokens.clear();
            seq_tokens.push(sep_tok);
            let feed_len = if include_eos {
                tail.len()
            } else {
                tail.len().saturating_sub(1)
            };
            seq_tokens.extend_from_slice(&tail[..feed_len]);
            let seq_len = seq_tokens.len();
            if stem_len + seq_len > cfg.context {
                results.push(f64::NEG_INFINITY);
                continue;
            }
            buf.ws.ensure_capacity(seq_len, c, vocab);
            Self::run_incremental_blocks(
                weights,
                &mut buf.kv,
                &mut buf.ws,
                &seq_tokens,
                stem_len,
                max_prefix,
                scale,
            );

            let ws = &mut buf.ws;
            layer_norm_rows(
                &ws.x[..seq_len * c],
                seq_len,
                c,
                &weights.ln_f.gamma,
                &weights.ln_f.beta,
                &mut ws.norm[..seq_len * c],
            );

            let allowed_pos = per_tail_allowed
                .and_then(|all| all.get(tail_idx))
                .and_then(|opt| opt.as_ref())
                .filter(|pos_lists| {
                    pos_lists.len() == seq_len && pos_lists.iter().all(|l| !l.is_empty())
                });

            if let Some(pos_lists) = allowed_pos {
                let mut union_rows: Vec<u32> = Vec::new();
                for list in pos_lists {
                    union_rows.extend_from_slice(list);
                }
                union_rows.sort_unstable();
                union_rows.dedup();
                let u_len = union_rows.len();
                if ws.logits.len() < seq_len * u_len {
                    ws.logits.resize(seq_len * u_len, 0.0);
                }
                let logits = &mut ws.logits[..seq_len * u_len];
                weights.head.matmul_rows_into(
                    &ws.norm[..seq_len * c],
                    seq_len,
                    &union_rows,
                    &mut ws.xq,
                    &mut ws.xs,
                    logits,
                );
                let mut total_lp = 0.0f64;
                for (pos, &target) in tail.iter().enumerate() {
                    let row = &logits[pos * u_len..(pos + 1) * u_len];
                    total_lp += log_prob_of_token_subset(row, &union_rows, &pos_lists[pos], target);
                }
                if include_eos {
                    let pos = tail.len();
                    let row = &logits[pos * u_len..(pos + 1) * u_len];
                    total_lp += log_prob_of_token_subset(row, &union_rows, &pos_lists[pos], EOS);
                }
                results.push(total_lp);
            } else {
                if ws.logits.len() < seq_len * vocab {
                    ws.logits.resize(seq_len * vocab, 0.0);
                }
                let logits = &mut ws.logits[..seq_len * vocab];
                weights.head.matmul_into(
                    &ws.norm[..seq_len * c],
                    seq_len,
                    None,
                    &mut ws.xq,
                    &mut ws.xs,
                    logits,
                );

                let mut total_lp = 0.0f64;
                for (pos, &target) in tail.iter().enumerate() {
                    let row = &logits[pos * vocab..(pos + 1) * vocab];
                    total_lp += log_prob_of_token(row, target);
                }
                if include_eos {
                    let row = &logits[tail.len() * vocab..(tail.len() + 1) * vocab];
                    total_lp += log_prob_of_token(row, EOS);
                }
                results.push(total_lp);
            }
        }

        if let Ok(mut guard) = weights.buffers.lock() {
            *guard = Some(buf);
        }
        results
    }

    #[allow(clippy::too_many_arguments)]
    fn run_incremental_blocks(
        weights: &CpuFastWeights,
        kv: &mut SplitKvCache,
        ws: &mut Workspace,
        tokens: &[u32],
        lcp: usize,
        max_prefix: usize,
        scale: f32,
    ) {
        let c = weights.cfg.n_embd;
        let h = weights.cfg.n_head;
        let d = c / h;
        let new_t = tokens.len();
        for (idx, &tok) in tokens.iter().enumerate() {
            let pos_i = lcp + idx;
            let dst = &mut ws.x[idx * c..(idx + 1) * c];
            if (tok as usize) < weights.tok_emb.rows() {
                weights.tok_emb.row_into(tok as usize, dst);
            } else {
                dst.fill(0.0);
            }
            let pos = &weights.pos_emb[pos_i * c..(pos_i + 1) * c];
            for (v, &p) in dst.iter_mut().zip(pos) {
                *v += p;
            }
        }
        for (layer, block) in weights.blocks.iter().enumerate() {
            layer_norm_rows(
                &ws.x[..new_t * c],
                new_t,
                c,
                &block.ln1.gamma,
                &block.ln1.beta,
                &mut ws.norm[..new_t * c],
            );
            block.qkv.forward_into(
                &ws.norm[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.qkv[..new_t * 3 * c],
            );
            prefill_attention_incremental(
                &ws.qkv[..new_t * 3 * c],
                lcp,
                new_t,
                max_prefix,
                h,
                d,
                scale,
                &mut kv.prefix_k[layer],
                &mut kv.prefix_v[layer],
                &mut ws.attn_out[..new_t * c],
            );
            block.attn_proj.forward_into(
                &ws.attn_out[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..new_t * c],
            );
            add_inplace(&mut ws.x[..new_t * c], &ws.proj[..new_t * c]);

            layer_norm_rows(
                &ws.x[..new_t * c],
                new_t,
                c,
                &block.ln2.gamma,
                &block.ln2.beta,
                &mut ws.norm[..new_t * c],
            );
            block.fc.forward_into(
                &ws.norm[..new_t * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.fc[..new_t * 4 * c],
            );
            gelu_erf_inplace(&mut ws.fc[..new_t * 4 * c]);
            block.mlp_proj.forward_into(
                &ws.fc[..new_t * 4 * c],
                new_t,
                &mut ws.xq,
                &mut ws.xs,
                &mut ws.proj[..new_t * c],
            );
            add_inplace(&mut ws.x[..new_t * c], &ws.proj[..new_t * c]);
        }
    }
}
