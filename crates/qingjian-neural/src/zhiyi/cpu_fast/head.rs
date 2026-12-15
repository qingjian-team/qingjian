//! 读出头：选词头 / `p2c_head` 各层、选词打分与 `compose` 字音约束读出。

use super::ops::{attend_into, layer_norm_rows, split_qkv};
use super::{
    CachedPrefix, ComposeHeadCpu, CpuForward, CpuState, HeadLayerCpu, KvLayers, PREFIX_CACHE_SLOTS,
    extract_prefix_kv,
};
use crate::NeuralError;
use crate::zhiyi::input::Sequence;

impl CpuForward {
    /// 跑选词头或 `p2c_head` 各层（原地更新 `state.x[..len * width]`）。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_head_layers(
        &self,
        layers: &[HeadLayerCpu],
        type_emb: &[f32],
        len: usize,
        start_pos: usize,
        prefix_block: Option<usize>,
        prefix_kv: Option<&[(Vec<f32>, Vec<f32>)]>,
        prefix_len: usize,
        record_prefix: Option<(usize, &mut KvLayers)>,
        state: &mut CpuState,
    ) {
        let w = self.width;
        let heads = self.heads;
        let hd = self.head_dim;

        for pos in 0..len {
            let dst = &mut state.x[pos * w..(pos + 1) * w];
            for i in 0..w {
                dst[i] += type_emb[i];
            }
        }

        state.norm.resize(len * w, 0.0);
        state.qkv.resize(len * 3 * w, 0.0);
        state.q.resize(len * w, 0.0);
        state.k.resize(len * w, 0.0);
        state.v.resize(len * w, 0.0);
        state.attn_out.resize(len * w, 0.0);
        state.proj_out.resize(len * w, 0.0);

        let mut record_prefix = record_prefix;
        if let Some((_, rec)) = record_prefix.as_mut() {
            rec.clear();
            rec.reserve(layers.len());
        }

        for (layer_idx, layer) in layers.iter().enumerate() {
            layer_norm_rows(
                &state.x,
                len,
                w,
                &layer.norm1_w,
                Some(&layer.norm1_b),
                self.head_eps,
                &mut state.norm,
            );
            layer.in_proj.matmul_into(
                &state.norm[..len * w],
                len,
                &mut state.q_scratch,
                &mut state.qkv[..len * 3 * w],
            );
            split_qkv(
                &state.qkv,
                len,
                heads,
                hd,
                &mut state.q[..len * w],
                &mut state.k[..len * w],
                &mut state.v[..len * w],
            );
            if let Some((rec_len, rec)) = record_prefix.as_mut() {
                rec.push(extract_prefix_kv(
                    &state.k[..len * w],
                    &state.v[..len * w],
                    heads,
                    len,
                    *rec_len,
                    hd,
                ));
            }
            let pref = prefix_kv.map(|kv| {
                let (pk, pv) = &kv[layer_idx];
                (pk.as_slice(), pv.as_slice(), prefix_len)
            });
            attend_into(
                &state.q[..len * w],
                pref,
                &state.k[..len * w],
                &state.v[..len * w],
                heads,
                len,
                start_pos,
                hd,
                prefix_block,
                None,
                &mut state.scores,
                &mut state.attn_out[..len * w],
            );
            layer.out_proj.matmul_into(
                &state.attn_out[..len * w],
                len,
                &mut state.q_scratch,
                &mut state.proj_out[..len * w],
            );
            for i in 0..len * w {
                state.x[i] += state.proj_out[i];
            }

            layer_norm_rows(
                &state.x,
                len,
                w,
                &layer.norm2_w,
                Some(&layer.norm2_b),
                self.head_eps,
                &mut state.norm,
            );
            let ffn = layer.ffn_dim;
            state.mlp_in.resize(len * ffn, 0.0);
            layer.linear1.matmul_into(
                &state.norm[..len * w],
                len,
                &mut state.q_scratch,
                &mut state.mlp_in[..len * ffn],
            );
            for v in &mut state.mlp_in[..len * ffn] {
                if *v < 0.0 {
                    *v = 0.0;
                }
            }
            layer.linear2.matmul_into(
                &state.mlp_in[..len * ffn],
                len,
                &mut state.q_scratch,
                &mut state.proj_out[..len * w],
            );
            for i in 0..len * w {
                state.x[i] += state.proj_out[i];
            }
        }
    }

    /// 跑编码器 + 选词头：
    /// - 命中前缀 KV 缓存时只算后缀 `[prefix_len..t]`；
    /// - 未命中时单遍跑全序列 `[0..t]` 并顺带把前缀 `[0..prefix_len]` 的每层 K/V 记入缓存（避免冷查询跑两遍）。
    pub(super) fn forward_choice_head(
        &self,
        sequence: &Sequence,
        state: &mut CpuState,
    ) -> Result<(usize, usize), NeuralError> {
        let t = sequence.ids.len();
        let first_sep = sequence.ids.iter().position(|&id| id == self.sep_token);
        let can_cache_prefix = self.prefix_mask && first_sep.is_some_and(|s| s + 1 < t) && {
            let p = first_sep.unwrap() + 1;
            sequence.units[..p].iter().all(|&u| u == 0)
                && sequence.markers.iter().all(|&m| m as usize >= p)
        };

        if !can_cache_prefix {
            let block = self.prefix_mask.then(|| first_sep.map_or(t, |s| s + 1));
            self.embed_range(
                &sequence.ids,
                &sequence.units,
                &sequence.markers,
                0,
                t,
                state,
            )?;
            self.run_encoder(t, 0, block, None, 0, None, state);
            self.run_head_layers(
                &self.choice_head,
                &self.type_emb_choice,
                t,
                0,
                block,
                None,
                0,
                None,
                state,
            );
            return Ok((0, t));
        }

        let prefix_len = first_sep.unwrap() + 1;
        let prefix_ids = &sequence.ids[..prefix_len];

        // 命中缓存：只算后缀
        if let Some(idx) = state
            .prefix_cache
            .iter()
            .position(|entry| entry.ids == prefix_ids)
        {
            let cached = state.prefix_cache.remove(idx);
            let suf_len = t - prefix_len;
            let res = self.embed_range(
                &sequence.ids,
                &sequence.units,
                &sequence.markers,
                prefix_len,
                suf_len,
                state,
            );
            if res.is_ok() {
                self.run_encoder(
                    suf_len,
                    prefix_len,
                    None,
                    Some(&cached.enc_kv),
                    prefix_len,
                    None,
                    state,
                );
                self.run_head_layers(
                    &self.choice_head,
                    &self.type_emb_choice,
                    suf_len,
                    prefix_len,
                    None,
                    Some(&cached.head_kv),
                    prefix_len,
                    None,
                    state,
                );
            }
            state.prefix_cache.push(cached);
            res?;
            return Ok((prefix_len, suf_len));
        }

        // 未命中：单遍全序列前向，同时截取前 `prefix_len` 位置的每层 K/V 存入缓存
        self.embed_range(
            &sequence.ids,
            &sequence.units,
            &sequence.markers,
            0,
            t,
            state,
        )?;
        let mut enc_kv = Vec::with_capacity(self.layers.len());
        self.run_encoder(
            t,
            0,
            Some(prefix_len),
            None,
            0,
            Some((prefix_len, &mut enc_kv)),
            state,
        );
        let mut head_kv = Vec::with_capacity(self.choice_head.len());
        self.run_head_layers(
            &self.choice_head,
            &self.type_emb_choice,
            t,
            0,
            Some(prefix_len),
            None,
            0,
            Some((prefix_len, &mut head_kv)),
            state,
        );
        if state.prefix_cache.len() >= PREFIX_CACHE_SLOTS {
            state.prefix_cache.remove(0);
        }
        state.prefix_cache.push(CachedPrefix {
            ids: prefix_ids.to_vec(),
            enc_kv,
            head_kv,
        });
        Ok((0, t))
    }

    pub(super) fn run_compose_readout(
        &self,
        compose: &ComposeHeadCpu,
        sequence: &Sequence,
        slots: &[u32],
        allowed: Option<&[Option<&[u32]>]>,
        state: &mut CpuState,
    ) -> Result<Vec<Vec<f32>>, NeuralError> {
        let base_pos = if self.shared_head {
            let (base, _) = self.forward_choice_head(sequence, state)?;
            base
        } else {
            // 1.4V2-Long-L12：独立 `p2c_head`（用 `type_emb[1]`）
            let t = sequence.ids.len();
            let block = self.prefix_mask.then(|| {
                sequence
                    .ids
                    .iter()
                    .position(|&id| id == self.sep_token)
                    .map_or(t, |s| s + 1)
            });
            self.embed_range(
                &sequence.ids,
                &sequence.units,
                &sequence.markers,
                0,
                t,
                state,
            )?;
            self.run_encoder(t, 0, block, None, 0, None, state);
            let type_emb = self
                .type_emb_p2c
                .as_deref()
                .unwrap_or(&self.type_emb_choice);
            self.run_head_layers(
                &compose.p2c_layers,
                type_emb,
                t,
                0,
                block,
                None,
                0,
                None,
                state,
            );
            0
        };

        let w = self.width;
        let s_count = slots.len();
        state.proj_out.resize(s_count * w, 0.0);
        for (idx, &slot_pos) in slots.iter().enumerate() {
            let rel = (slot_pos as usize)
                .checked_sub(base_pos)
                .ok_or(NeuralError::Corrupt("slot position outside hidden slice"))?;
            state.proj_out[idx * w..(idx + 1) * w]
                .copy_from_slice(&state.x[rel * w..(rel + 1) * w]);
        }

        state.norm.resize(s_count * w, 0.0);
        layer_norm_rows(
            &state.proj_out,
            s_count,
            w,
            &compose.out_norm_w,
            Some(&compose.out_norm_b),
            self.head_eps,
            &mut state.norm,
        );

        state.attn_out.resize(s_count * w, 0.0);
        compose.out_linear.matmul_into(
            &state.norm[..s_count * w],
            s_count,
            &mut state.q_scratch,
            &mut state.attn_out[..s_count * w],
        );

        let num_chars = compose.char_emb.rows;
        let char_view = compose.char_emb.view(&self.st)?;
        state.row_scratch.resize(w, 0.0);
        let mut out = Vec::with_capacity(s_count);
        for s_idx in 0..s_count {
            let q = &state.attn_out[s_idx * w..(s_idx + 1) * w];
            let mask = allowed.and_then(|list| list.get(s_idx).copied().flatten());
            if let Some(cols) = mask {
                let mut row = vec![f32::NEG_INFINITY; num_chars];
                for &col in cols {
                    let c = col as usize;
                    if c < num_chars {
                        let dot = char_view.dot_row(c, q, &mut state.row_scratch);
                        row[c] = dot + compose.char_bias[c];
                    }
                }
                out.push(row);
            } else {
                let mut row = vec![0f32; num_chars];
                for (c, slot) in row.iter_mut().enumerate() {
                    let dot = char_view.dot_row(c, q, &mut state.row_scratch);
                    *slot = dot + compose.char_bias[c];
                }
                out.push(row);
            }
        }
        Ok(out)
    }
}
