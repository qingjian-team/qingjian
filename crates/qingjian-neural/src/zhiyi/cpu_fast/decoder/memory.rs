//! 交叉注意力的记忆：把编码器输出与 n-gram 记忆位投影成每层的 K/V，上文不变时复用算过的前缀。

use super::super::KvLayers;
use super::super::ops::layer_norm_rows;
use super::{DecoderCpu, DecoderScratch};

/// 交叉注意力预计算好的记忆 K/V（每层 `k, v` 各为 `[heads, mem_len, head_dim]`）。
pub(in crate::zhiyi::cpu_fast) struct MemoryKv {
    pub mem_len: usize,
    pub layers: KvLayers,
}

impl DecoderCpu {
    /// 编码器隐状态（已加 `type_emb[0]`，`len` 个位置）过输入投影与归一化，写进 `scratch.mem` 开头。
    fn project_mem(&self, hidden: &[f32], len: usize, scratch: &mut DecoderScratch) {
        let d = self.dim;
        scratch.mem_proj.resize(len * d, 0.0);
        self.mem_in_lin.matmul_into(
            &hidden[..len * self.enc_width],
            len,
            &mut scratch.q_scratch,
            &mut scratch.mem_proj[..len * d],
        );
        scratch.mem.resize(len * d, 0.0);
        layer_norm_rows(
            &scratch.mem_proj[..len * d],
            len,
            d,
            &self.mem_in_norm_w,
            Some(&self.mem_in_norm_b),
            self.eps,
            &mut scratch.mem[..len * d],
        );
    }

    /// 把 `scratch.mem[..len * dim]` 投影为每层交叉注意力的 `(K, V)`（各 `[heads, len, hd]`）。
    fn project_ca_kv_from_mem(&self, len: usize, scratch: &mut DecoderScratch) -> KvLayers {
        let d = self.dim;
        let heads = self.heads;
        let hd = self.head_dim;
        scratch.ca_kv_buf.resize(len * 2 * d, 0.0);
        let mut layers = Vec::with_capacity(self.layers.len());
        for layer in &self.layers {
            layer.ca_kv.matmul_into(
                &scratch.mem[..len * d],
                len,
                &mut scratch.q_scratch,
                &mut scratch.ca_kv_buf[..len * 2 * d],
            );
            let mut mk = vec![0f32; heads * len * hd];
            let mut mv = vec![0f32; heads * len * hd];
            for pos in 0..len {
                let row = &scratch.ca_kv_buf[pos * 2 * d..(pos + 1) * 2 * d];
                for h_idx in 0..heads {
                    let dst = (h_idx * len + pos) * hd;
                    let src_k = h_idx * hd;
                    let src_v = d + h_idx * hd;
                    mk[dst..dst + hd].copy_from_slice(&row[src_k..src_k + hd]);
                    mv[dst..dst + hd].copy_from_slice(&row[src_v..src_v + hd]);
                }
            }
            layers.push((mk, mv));
        }
        layers
    }

    /// 每层交叉注意力的 K/V：编码器全部 `enc_len` 个位置，后面接可选的 n-gram 记忆位。
    pub fn prepare_memory(
        &self,
        hidden: &[f32],
        enc_len: usize,
        ngram_mem: Option<&[f32]>,
        scratch: &mut DecoderScratch,
    ) -> MemoryKv {
        self.project_mem(hidden, enc_len, scratch);
        if let Some(extra) = ngram_mem {
            scratch.mem.extend_from_slice(extra);
        }
        let mem_len = scratch.mem.len() / self.dim;
        MemoryKv {
            mem_len,
            layers: self.project_ca_kv_from_mem(mem_len, scratch),
        }
    }

    /// 冷启动整句时一次性算好交叉注意力 K/V，并顺带切出前缀段与 n-gram 4 位的缓存供后续按键复用。
    pub fn prepare_memory_split(
        &self,
        h: &[f32],
        enc_len: usize,
        prefix_len: usize,
        extra_mem: Option<&[f32]>,
        scratch: &mut DecoderScratch,
    ) -> (MemoryKv, KvLayers, KvLayers) {
        let mem_kv = self.prepare_memory(h, enc_len, extra_mem, scratch);
        let heads = self.heads;
        let hd = self.head_dim;
        let total = mem_kv.mem_len;
        let extra_len = total - enc_len;
        let mut pref_layers = Vec::with_capacity(mem_kv.layers.len());
        let mut ng_layers = Vec::with_capacity(mem_kv.layers.len());
        for (mk, mv) in &mem_kv.layers {
            let mut pk = Vec::with_capacity(heads * prefix_len * hd);
            let mut pv = Vec::with_capacity(heads * prefix_len * hd);
            let mut nk = Vec::with_capacity(heads * extra_len * hd);
            let mut nv = Vec::with_capacity(heads * extra_len * hd);
            for h_idx in 0..heads {
                let base = h_idx * total * hd;
                pk.extend_from_slice(&mk[base..base + prefix_len * hd]);
                pv.extend_from_slice(&mv[base..base + prefix_len * hd]);
                nk.extend_from_slice(&mk[base + enc_len * hd..base + total * hd]);
                nv.extend_from_slice(&mv[base + enc_len * hd..base + total * hd]);
            }
            pref_layers.push((pk, pv));
            ng_layers.push((nk, nv));
        }
        (mem_kv, pref_layers, ng_layers)
    }

    /// 前缀缓存命中时：只投影后缀 `suf_len` 位置的记忆，并与缓存的前缀及 n-gram 记忆 K/V 拼接。
    pub fn prepare_memory_with_prefix(
        &self,
        suf_h: &[f32],
        suf_len: usize,
        prefix_len: usize,
        prefix_kv: &[(Vec<f32>, Vec<f32>)],
        ngram_kv: &[(Vec<f32>, Vec<f32>)],
        scratch: &mut DecoderScratch,
    ) -> MemoryKv {
        self.project_mem(suf_h, suf_len, scratch);
        let suf_kv = self.project_ca_kv_from_mem(suf_len, scratch);
        let heads = self.heads;
        let hd = self.head_dim;
        let ng_len = ngram_kv.first().map_or(0, |(k, _)| k.len() / (heads * hd));
        let total = prefix_len + suf_len + ng_len;
        let mut layers = Vec::with_capacity(self.layers.len());
        for l in 0..self.layers.len() {
            let (pk, pv) = &prefix_kv[l];
            let (sk, sv) = &suf_kv[l];
            let (nk, nv) = &ngram_kv[l];
            let mut mk = Vec::with_capacity(heads * total * hd);
            let mut mv = Vec::with_capacity(heads * total * hd);
            for h_idx in 0..heads {
                mk.extend_from_slice(&pk[h_idx * prefix_len * hd..(h_idx + 1) * prefix_len * hd]);
                mk.extend_from_slice(&sk[h_idx * suf_len * hd..(h_idx + 1) * suf_len * hd]);
                mk.extend_from_slice(&nk[h_idx * ng_len * hd..(h_idx + 1) * ng_len * hd]);
                mv.extend_from_slice(&pv[h_idx * prefix_len * hd..(h_idx + 1) * prefix_len * hd]);
                mv.extend_from_slice(&sv[h_idx * suf_len * hd..(h_idx + 1) * suf_len * hd]);
                mv.extend_from_slice(&nv[h_idx * ng_len * hd..(h_idx + 1) * ng_len * hd]);
            }
            layers.push((mk, mv));
        }
        MemoryKv {
            mem_len: total,
            layers,
        }
    }
}
