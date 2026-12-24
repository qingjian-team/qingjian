//! 解码器走一步：给每条活跃的束算下一个词元的 logits。

use candle_core::safetensors::MmapedSafetensors;

use super::super::ops::{MmapTable, fast_exp_neg, layer_norm_rows};
use super::{DecoderCpu, DecoderScratch, MemoryKv};
use crate::NeuralError;
use crate::hanzhang::{axpy_f32, dot_f32};

impl DecoderCpu {
    /// 投影整句编码器的槽位状态（仅算 `positions` 指向的 `<mask>` 与末尾 `<eos>`）。
    pub fn project_slots(
        &self,
        h: &[f32],
        positions: &[usize],
        scratch: &mut DecoderScratch,
    ) -> Vec<f32> {
        let n = positions.len();
        let w = self.enc_width;
        let d = self.dim;
        let mut gathered = vec![0f32; n * w];
        for (i, &pos) in positions.iter().enumerate() {
            gathered[i * w..(i + 1) * w].copy_from_slice(&h[pos * w..(pos + 1) * w]);
        }
        let mut out = vec![0f32; n * d];
        self.slot_in
            .matmul_into(&gathered, n, &mut scratch.q_scratch, &mut out);
        out
    }

    /// 给 `prev_tokens.len()` 条束各走一步，`scratch.logits` 每条一行，列是 [`ComposeVocab`](super::vocab::ComposeVocab) 的行号。
    /// `parents` 是每条束接的上一步那条束，`slot_indices` 是它下一个要写的槽位。
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &self,
        st: &MmapedSafetensors,
        tok_emb: &MmapTable,
        mem_kv: &MemoryKv,
        step: usize,
        prev_tokens: &[u32],
        parents: &[usize],
        slot_states: &[f32],
        slot_indices: &[usize],
        scratch: &mut DecoderScratch,
    ) -> Result<(), NeuralError> {
        let n = prev_tokens.len();
        let d = self.dim;
        let w = self.enc_width;
        let heads = self.heads;
        let hd = self.head_dim;
        let scale = 1.0 / (hd as f32).sqrt();

        scratch.x.resize(n * d, 0.0);
        if step == 0 {
            for b in 0..n {
                scratch.x[b * d..(b + 1) * d].copy_from_slice(&self.start);
            }
        } else {
            let tok_view = tok_emb.view(st)?;
            scratch.tok_emb_buf.resize(n * w, 0.0);
            for (b, &tok) in prev_tokens.iter().enumerate() {
                tok_view.row_into(tok as usize, &mut scratch.tok_emb_buf[b * w..(b + 1) * w]);
            }
            self.tok_in.matmul_into(
                &scratch.tok_emb_buf[..n * w],
                n,
                &mut scratch.q_scratch,
                &mut scratch.x[..n * d],
            );
        }

        let pos_vec = &self.pos_emb[step * d..(step + 1) * d];
        for b in 0..n {
            let dst = &mut scratch.x[b * d..(b + 1) * d];
            for i in 0..d {
                dst[i] += pos_vec[i];
            }
        }
        for (b, &slot) in slot_indices.iter().enumerate() {
            let src = &slot_states[slot * d..(slot + 1) * d];
            for (dst, src) in scratch.x[b * d..(b + 1) * d].iter_mut().zip(src) {
                *dst += src;
            }
        }

        // 按每条束接的是上一步哪条，把前面几步的 K/V 挪到另一份缓冲里再换用它
        if step > 0 {
            let layers_n = self.layers.len();
            let max_beams = scratch.kv_max_beams;
            let max_pos = scratch.kv_max_pos;
            let copy_len = step * hd;
            let (src_k, dst_k) = if scratch.kv_flip {
                (&scratch.kv_k_b, &mut scratch.kv_k_a)
            } else {
                (&scratch.kv_k_a, &mut scratch.kv_k_b)
            };
            let (src_v, dst_v) = if scratch.kv_flip {
                (&scratch.kv_v_b, &mut scratch.kv_v_a)
            } else {
                (&scratch.kv_v_a, &mut scratch.kv_v_b)
            };
            for l in 0..layers_n {
                for (b, &par) in parents.iter().enumerate() {
                    for h in 0..heads {
                        let s_off = (((l * max_beams + par) * heads + h) * max_pos) * hd;
                        let d_off = (((l * max_beams + b) * heads + h) * max_pos) * hd;
                        dst_k[d_off..d_off + copy_len]
                            .copy_from_slice(&src_k[s_off..s_off + copy_len]);
                        dst_v[d_off..d_off + copy_len]
                            .copy_from_slice(&src_v[s_off..s_off + copy_len]);
                    }
                }
            }
            scratch.kv_flip = !scratch.kv_flip;
        }

        scratch.norm.resize(n * d, 0.0);
        scratch.qkv.resize(n * 3 * d, 0.0);
        scratch.attn_out.resize(n * d, 0.0);
        scratch.proj_out.resize(n * d, 0.0);
        let mem_len = mem_kv.mem_len;
        scratch.scores.resize(mem_len.max(step + 1), 0.0);

        for (layer_idx, layer) in self.layers.iter().enumerate() {
            // 因果自注意力
            layer_norm_rows(
                &scratch.x[..n * d],
                n,
                d,
                &layer.norm1_w,
                Some(&layer.norm1_b),
                self.eps,
                &mut scratch.norm[..n * d],
            );
            layer.sa_in.matmul_into(
                &scratch.norm[..n * d],
                n,
                &mut scratch.q_scratch,
                &mut scratch.qkv[..n * 3 * d],
            );
            scratch.attn_out[..n * d].fill(0.0);
            let kv_k = if scratch.kv_flip {
                &mut scratch.kv_k_b
            } else {
                &mut scratch.kv_k_a
            };
            let kv_v = if scratch.kv_flip {
                &mut scratch.kv_v_b
            } else {
                &mut scratch.kv_v_a
            };
            let max_beams = scratch.kv_max_beams;
            let max_pos = scratch.kv_max_pos;
            let seq_len = step + 1;
            for b in 0..n {
                let row = &scratch.qkv[b * 3 * d..(b + 1) * 3 * d];
                for h in 0..heads {
                    let q_vec = &row[h * hd..(h + 1) * hd];
                    let k_vec = &row[d + h * hd..d + (h + 1) * hd];
                    let v_vec = &row[2 * d + h * hd..2 * d + (h + 1) * hd];
                    let base = (((layer_idx * max_beams + b) * heads + h) * max_pos) * hd;
                    kv_k[base + step * hd..base + (step + 1) * hd].copy_from_slice(k_vec);
                    kv_v[base + step * hd..base + (step + 1) * hd].copy_from_slice(v_vec);

                    let mut max_s = f32::NEG_INFINITY;
                    for j in 0..seq_len {
                        let s = dot_f32(q_vec, &kv_k[base + j * hd..base + (j + 1) * hd]) * scale;
                        scratch.scores[j] = s;
                        if s > max_s {
                            max_s = s;
                        }
                    }
                    let mut sum_exp = 0.0f32;
                    for s in &mut scratch.scores[..seq_len] {
                        let e = fast_exp_neg(*s - max_s);
                        *s = e;
                        sum_exp += e;
                    }
                    let inv = 1.0 / sum_exp;
                    let dst = &mut scratch.attn_out[b * d + h * hd..b * d + (h + 1) * hd];
                    for j in 0..seq_len {
                        axpy_f32(
                            dst,
                            &kv_v[base + j * hd..base + (j + 1) * hd],
                            scratch.scores[j] * inv,
                        );
                    }
                }
            }
            layer.sa_out.matmul_into(
                &scratch.attn_out[..n * d],
                n,
                &mut scratch.q_scratch,
                &mut scratch.proj_out[..n * d],
            );
            for i in 0..n * d {
                scratch.x[i] += scratch.proj_out[i];
            }

            // 对记忆的交叉注意力
            layer_norm_rows(
                &scratch.x[..n * d],
                n,
                d,
                &layer.norm2_w,
                Some(&layer.norm2_b),
                self.eps,
                &mut scratch.norm[..n * d],
            );
            layer.ca_q.matmul_into(
                &scratch.norm[..n * d],
                n,
                &mut scratch.q_scratch,
                &mut scratch.qkv[..n * d],
            );
            scratch.attn_out[..n * d].fill(0.0);
            let (mk, mv) = &mem_kv.layers[layer_idx];
            for b in 0..n {
                let q_row = &scratch.qkv[b * d..(b + 1) * d];
                for h in 0..heads {
                    let q_vec = &q_row[h * hd..(h + 1) * hd];
                    let mk_h = &mk[h * mem_len * hd..(h + 1) * mem_len * hd];
                    let mv_h = &mv[h * mem_len * hd..(h + 1) * mem_len * hd];
                    let mut max_s = f32::NEG_INFINITY;
                    for j in 0..mem_len {
                        let s = dot_f32(q_vec, &mk_h[j * hd..(j + 1) * hd]) * scale;
                        scratch.scores[j] = s;
                        if s > max_s {
                            max_s = s;
                        }
                    }
                    let mut sum_exp = 0.0f32;
                    for s in &mut scratch.scores[..mem_len] {
                        let e = fast_exp_neg(*s - max_s);
                        *s = e;
                        sum_exp += e;
                    }
                    let inv = 1.0 / sum_exp;
                    let dst = &mut scratch.attn_out[b * d + h * hd..b * d + (h + 1) * hd];
                    for j in 0..mem_len {
                        axpy_f32(dst, &mv_h[j * hd..(j + 1) * hd], scratch.scores[j] * inv);
                    }
                }
            }
            layer.ca_out.matmul_into(
                &scratch.attn_out[..n * d],
                n,
                &mut scratch.q_scratch,
                &mut scratch.proj_out[..n * d],
            );
            for i in 0..n * d {
                scratch.x[i] += scratch.proj_out[i];
            }

            // FFN
            layer_norm_rows(
                &scratch.x[..n * d],
                n,
                d,
                &layer.norm3_w,
                Some(&layer.norm3_b),
                self.eps,
                &mut scratch.norm[..n * d],
            );
            let ffn = layer.ffn_dim;
            scratch.ffn.resize(n * ffn, 0.0);
            layer.linear1.matmul_into(
                &scratch.norm[..n * d],
                n,
                &mut scratch.q_scratch,
                &mut scratch.ffn[..n * ffn],
            );
            for v in &mut scratch.ffn[..n * ffn] {
                if *v < 0.0 {
                    *v = 0.0;
                }
            }
            layer.linear2.matmul_into(
                &scratch.ffn[..n * ffn],
                n,
                &mut scratch.q_scratch,
                &mut scratch.proj_out[..n * d],
            );
            for i in 0..n * d {
                scratch.x[i] += scratch.proj_out[i];
            }
        }

        // 输出投影与读出
        layer_norm_rows(
            &scratch.x[..n * d],
            n,
            d,
            &self.out_norm_w,
            Some(&self.out_norm_b),
            self.eps,
            &mut scratch.norm[..n * d],
        );
        scratch.out_hid.resize(n * w, 0.0);
        self.out_lin.matmul_into(
            &scratch.norm[..n * d],
            n,
            &mut scratch.q_scratch,
            &mut scratch.out_hid[..n * w],
        );
        let out_rows = self.readout.weight.rows();
        scratch.logits.resize(n * out_rows, 0.0);
        self.readout.matmul_into(
            &scratch.out_hid[..n * w],
            n,
            &mut scratch.q_scratch,
            &mut scratch.logits[..n * out_rows],
        );
        Ok(())
    }
}
