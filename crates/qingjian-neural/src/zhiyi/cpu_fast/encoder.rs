//! 编码器：按段构造嵌入，跑全部层（可顺带录前缀 KV，或命中前缀缓存只算后缀）。

use super::ops::{apply_rope_heads, attend_into, geglu_erf_into, layer_norm_rows, split_qkv};
use super::{CpuForward, CpuState, KvLayers, extract_prefix_kv};
use crate::NeuralError;

impl CpuForward {
    /// 构造 `[start..start + len]` 段的嵌入并做 `emb_norm`，写到 `state.x[..len * width]`。
    pub(super) fn embed_range(
        &self,
        ids: &[u32],
        units: &[u32],
        markers: &[u32],
        start: usize,
        len: usize,
        state: &mut CpuState,
    ) -> Result<(), NeuralError> {
        let w = self.width;
        state.norm.resize(len * w, 0.0);
        state.x.resize(len * w, 0.0);
        state.row_scratch.resize(w, 0.0);
        let unit_stride = self.unit_emb.rows as u32;
        let tok_view = self.tok_emb.view(&self.st)?;
        let unit_view = self.unit_emb.view(&self.st)?;

        for rel in 0..len {
            let p = start + rel;
            let raw_id = ids[p] as usize;
            let tok_row = if self.vocab_remap.is_empty() {
                raw_id
            } else {
                self.vocab_remap.get(raw_id).copied().unwrap_or(0) as usize
            };
            let dst = &mut state.norm[rel * w..(rel + 1) * w];
            tok_view.row_into(tok_row, dst);

            let u = units[p];
            if let Some(tone_emb) = &self.tone_emb {
                let plain = (u % unit_stride) as usize;
                let tone = (u / unit_stride) as usize;
                unit_view.row_into(plain, &mut state.row_scratch);
                for i in 0..w {
                    dst[i] += state.row_scratch[i];
                }
                if (tone + 1) * w <= tone_emb.len() {
                    let t_row = &tone_emb[tone * w..(tone + 1) * w];
                    for i in 0..w {
                        dst[i] += t_row[i];
                    }
                }
            } else {
                unit_view.row_into(u as usize, &mut state.row_scratch);
                for i in 0..w {
                    dst[i] += state.row_scratch[i];
                }
            }
        }

        if let Some(cand_emb) = &self.cand_emb {
            for &m in markers {
                let p = m as usize;
                if p >= start && p < start + len {
                    let dst = &mut state.norm[(p - start) * w..(p - start + 1) * w];
                    for i in 0..w {
                        dst[i] += cand_emb[i];
                    }
                }
            }
        }

        if let Some(ng) = &self.ngram {
            ng.add_range(
                &self.st,
                ids,
                units,
                markers,
                start,
                len,
                w,
                &mut state.norm[..len * w],
                &mut state.ng_in,
                &mut state.ng_out,
                &mut state.ng_active,
                &mut state.q_scratch,
            )?;
        }

        layer_norm_rows(
            &state.norm,
            len,
            w,
            &self.emb_norm,
            None,
            self.eps,
            &mut state.x,
        );
        Ok(())
    }

    /// 跑编码器全部层（支持全序列单遍顺带录前缀 KV、或命中前缀缓存仅算后缀）。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn run_encoder(
        &self,
        len: usize,
        start_pos: usize,
        prefix_block: Option<usize>,
        prefix_kv: Option<&[(Vec<f32>, Vec<f32>)]>,
        prefix_len: usize,
        record_prefix: Option<(usize, &mut KvLayers)>,
        state: &mut CpuState,
    ) {
        let w = self.width;
        let inter = self.intermediate;
        let heads = self.heads;
        let hd = self.head_dim;
        state.ensure_rope(start_pos + len, hd, self.rope_theta);

        state.norm.resize(len * w, 0.0);
        state.qkv.resize(len * 3 * w, 0.0);
        state.q.resize(len * w, 0.0);
        state.k.resize(len * w, 0.0);
        state.v.resize(len * w, 0.0);
        state.attn_out.resize(len * w, 0.0);
        state.proj_out.resize(len * w, 0.0);
        state.mlp_in.resize(len * 2 * inter, 0.0);
        state.mlp_act.resize(len * inter, 0.0);

        let mut record_prefix = record_prefix;
        if let Some((_, rec)) = record_prefix.as_mut() {
            rec.clear();
            rec.reserve(self.layers.len());
        }

        for (layer_idx, layer) in self.layers.iter().enumerate() {
            let h_in: &[f32] = match &layer.attn_norm {
                Some(norm_w) => {
                    layer_norm_rows(&state.x, len, w, norm_w, None, self.eps, &mut state.norm);
                    &state.norm[..len * w]
                }
                None => &state.x[..len * w],
            };
            layer.wqkv.matmul_into(
                h_in,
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
            apply_rope_heads(
                &mut state.q[..len * w],
                heads,
                len,
                start_pos,
                hd,
                &state.rope_cos,
                &state.rope_sin,
            );
            apply_rope_heads(
                &mut state.k[..len * w],
                heads,
                len,
                start_pos,
                hd,
                &state.rope_cos,
                &state.rope_sin,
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
                layer.sliding.then_some(self.window),
                &mut state.scores,
                &mut state.attn_out[..len * w],
            );
            layer.wo.matmul_into(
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
                &layer.mlp_norm,
                None,
                self.eps,
                &mut state.norm,
            );
            layer.wi.matmul_into(
                &state.norm[..len * w],
                len,
                &mut state.q_scratch,
                &mut state.mlp_in[..len * 2 * inter],
            );
            geglu_erf_into(&state.mlp_in, len, inter, &mut state.mlp_act);
            layer.mlp_wo.matmul_into(
                &state.mlp_act[..len * inter],
                len,
                &mut state.q_scratch,
                &mut state.proj_out[..len * w],
            );
            for i in 0..len * w {
                state.x[i] += state.proj_out[i];
            }
        }

        layer_norm_rows(
            &state.x,
            len,
            w,
            &self.final_norm,
            None,
            self.eps,
            &mut state.norm,
        );
        state.x[..len * w].copy_from_slice(&state.norm[..len * w]);
    }
}
