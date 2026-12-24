//! 新一代知意模型的共享哈希 n-gram 记忆表（PQ16）：
//! `ngram.codes` 直接从 mmap 的 safetensors 零拷贝按行读取，不把 16–32 MB 码本表拷进堆内存。

use std::collections::HashMap;

use candle_core::safetensors::MmapedSafetensors;

use super::config::{NGramConfig, NextWordConfig};
use super::ops::{QLinearCpu, layer_norm_rows, read_f32_vec, read_i32_vec};
use super::q8_row::QuantScratch;
use crate::NeuralError;

const ABSENT: i64 = -7;

#[inline]
fn hash_row(salt: i64, keys: &[i64], rows: i64) -> usize {
    let mut x = salt.wrapping_mul(0x9E37_79B1).wrapping_add(12_345);
    for &t in keys {
        x = (x ^ (t + 1)).wrapping_mul(0x0000_0100_0000_01B3);
        x ^= x >> 29;
    }
    x.rem_euclid(rows) as usize
}

/// 解码器侧的 4 个 n-gram 记忆位投影与归一化。
struct DecoderMemoryProj {
    salt_offset: i64,
    old_ids: bool,
    eps: f32,
    proj: QLinearCpu,
    norm_w: Vec<f32>,
    norm_b: Vec<f32>,
    mem_type: Vec<f32>,
}

/// 编码器侧的 PQ16 n-gram 记忆表（词元键 + 可选音节槽位键 + 可选解码器记忆位）。
pub(super) struct NGramCpu {
    /// 16 × 256 × 4 = 16,384 floats（64 KB，常驻 L2 缓存）。
    books: Vec<f32>,
    /// 词元 id → 哈希原词表 id（32k 模型有映射表，256k 模型为空即原样使用）。
    idmap: Vec<i32>,
    rows: i64,
    sep: u32,
    proj: QLinearCpu,
    sproj: Option<QLinearCpu>,
    dec_mem: Option<DecoderMemoryProj>,
}

impl NGramCpu {
    pub fn load(
        st: &MmapedSafetensors,
        config: &NGramConfig,
        sep: u32,
        decoder: Option<&NextWordConfig>,
        q4_0: &HashMap<String, Vec<usize>>,
    ) -> Result<Option<Self>, NeuralError> {
        if st.get("ngram.codes").is_err() {
            return Ok(None);
        }
        let books = read_f32_vec(st, "ngram.codebooks")?;
        if books.len() != 16 * 256 * 4 {
            return Err(NeuralError::Corrupt("unexpected ngram.codebooks length"));
        }
        let idmap = if st.get("ngram.idmap").is_ok() {
            read_i32_vec(st, "ngram.idmap")?
        } else {
            Vec::new()
        };
        let proj = QLinearCpu::load(st, "ng_proj.weight", Some("ng_proj.bias"), q4_0)?;
        let sproj = if st.get("ng_sproj.weight").is_ok() {
            Some(QLinearCpu::load(
                st,
                "ng_sproj.weight",
                Some("ng_sproj.bias"),
                q4_0,
            )?)
        } else {
            None
        };
        let dec_mem = if let Some(decoder) = decoder
            && st.get("next.mem_proj.weight").is_ok()
        {
            let keys = config.decoder.as_ref();
            Some(DecoderMemoryProj {
                salt_offset: keys.map_or(0, |k| k.salt_offset),
                old_ids: keys.is_some_and(|k| k.old_ids),
                eps: decoder.layer_norm_epsilon,
                proj: QLinearCpu::load(
                    st,
                    "next.mem_proj.weight",
                    Some("next.mem_proj.bias"),
                    q4_0,
                )?,
                norm_w: read_f32_vec(st, "next.mem_norm.weight")?,
                norm_b: read_f32_vec(st, "next.mem_norm.bias")?,
                mem_type: read_f32_vec(st, "next.mem_type")?,
            })
        } else {
            None
        };
        Ok(Some(Self {
            books,
            idmap,
            rows: config.rows,
            sep,
            proj,
            sproj,
            dec_mem,
        }))
    }

    /// 解码器记忆后面接的 4 个 n-gram 位（`[4, dec_dim]`）：键是上文末尾几个词元，`gap_pos` 是上文后的第一个 `<eos>`。
    /// 训练时第 3、4 位还看右边的词元，整句生成没有右文，按缺省键算。
    pub fn decoder_memory(
        &self,
        st: &MmapedSafetensors,
        ids: &[u32],
        gap_pos: usize,
        q_scratch: &mut QuantScratch,
        out: &mut Vec<f32>,
    ) -> Result<bool, NeuralError> {
        let Some(dec) = &self.dec_mem else {
            return Ok(false);
        };
        if ids.is_empty() {
            return Ok(false);
        }
        let codes = st.get("ngram.codes")?.data();
        let l = ids.len() as i64;
        let g = gap_pos as i64;
        let tok = |t: u32| {
            if dec.old_ids {
                self.key_id(t)
            } else {
                i64::from(t)
            }
        };
        let at = |off: i64| tok(ids[(g + off).clamp(0, l - 1) as usize]);
        let (l1, l2, l3) = (at(-1), at(-2), at(-3));
        let s = dec.salt_offset;
        let keys = [
            hash_row(1 + s, &[l2, l1], self.rows),
            hash_row(2 + s, &[l3, l2, l1], self.rows),
            hash_row(3 + s, &[ABSENT, ABSENT], self.rows),
            hash_row(4 + s, &[l1, ABSENT], self.rows),
        ];
        let mut raw = [0f32; 4 * 64];
        for (j, &k) in keys.iter().enumerate() {
            self.gather_row(codes, k, &mut raw[j * 64..(j + 1) * 64]);
        }
        let dim = dec.proj.weight.rows();
        let mut proj = vec![0f32; 4 * dim];
        dec.proj.matmul_into(&raw, 4, q_scratch, &mut proj);
        for (dst, &ty) in proj.iter_mut().zip(&dec.mem_type) {
            *dst += ty;
        }
        out.resize(4 * dim, 0.0);
        layer_norm_rows(&proj, 4, dim, &dec.norm_w, Some(&dec.norm_b), dec.eps, out);
        Ok(true)
    }

    #[inline]
    fn key_id(&self, token: u32) -> i64 {
        if self.idmap.is_empty() {
            i64::from(token)
        } else {
            i64::from(self.idmap.get(token as usize).copied().unwrap_or(0))
        }
    }

    #[inline]
    fn gather_row(&self, codes: &[u8], row: usize, dst: &mut [f32]) {
        let row_codes = &codes[row * 16..(row + 1) * 16];
        for p in 0..16 {
            let c = row_codes[p] as usize;
            let src = &self.books[(p * 256 + c) * 4..(p * 256 + c) * 4 + 4];
            dst[p * 4..p * 4 + 4].copy_from_slice(src);
        }
    }

    /// 把位置区间 `start..start + len` 的 n-gram 词元与槽位投影累加到 `emb`（长度 `len * width`）。
    /// 对非活跃位置直接加偏置、跳过全零行的矩阵乘，与全序列矩阵乘逐位等价。
    #[allow(clippy::too_many_arguments)]
    pub fn add_range(
        &self,
        st: &MmapedSafetensors,
        ids: &[u32],
        units: &[u32],
        markers: &[u32],
        start: usize,
        len: usize,
        width: usize,
        emb: &mut [f32],
        in_buf: &mut Vec<f32>,
        out_buf: &mut Vec<f32>,
        active_pos: &mut Vec<usize>,
        q_scratch: &mut QuantScratch,
    ) -> Result<(), NeuralError> {
        let codes_view = st.get("ngram.codes")?;
        let codes = codes_view.data();
        let total = ids.len();
        let first_sep = ids.iter().position(|&t| t == self.sep).unwrap_or(0);
        let last = total.saturating_sub(1);
        let cl1 = self.key_id(ids[first_sep.saturating_sub(1)]);
        let cl2 = if first_sep >= 2 {
            self.key_id(ids[first_sep - 2])
        } else {
            ABSENT
        };
        let first_cand = markers
            .iter()
            .copied()
            .filter(|&m| (m as usize) > first_sep)
            .min()
            .map(|m| m as usize);

        // 1) 词元键：仅对上文段 (1..first_sep) 与候选段 (first_cand..last) 跑投影，其余位置只加偏置
        in_buf.clear();
        active_pos.clear();
        let mut row128 = [0f32; 128];
        for rel in 0..len {
            let p = start + rel;
            let in_ctx = p >= 1 && p < first_sep;
            let cand_start = markers
                .iter()
                .filter(|&&m| (m as usize) > first_sep && (m as usize) <= p)
                .map(|&m| m as usize)
                .max();
            let in_cand = match (first_cand, cand_start) {
                (Some(f), Some(_)) => p >= f && p < last,
                _ => false,
            };
            if in_ctx || in_cand {
                let cur = self.key_id(ids[p]);
                let mut prev1 = self.key_id(ids[p.saturating_sub(1)]);
                let mut prev2 = if p >= 2 {
                    self.key_id(ids[p - 2])
                } else {
                    ABSENT
                };
                if in_cand {
                    let off = p - cand_start.expect("cand_start checked");
                    let p1 = if off >= 1 { prev1 } else { cl1 };
                    let p2 = if off >= 2 {
                        prev2
                    } else if off == 1 {
                        cl1
                    } else {
                        cl2
                    };
                    prev1 = p1;
                    prev2 = p2;
                }
                let k2 = hash_row(1, &[prev1, cur], self.rows);
                let k3 = hash_row(2, &[prev2, prev1, cur], self.rows);
                self.gather_row(codes, k2, &mut row128[..64]);
                self.gather_row(codes, k3, &mut row128[64..128]);
                in_buf.extend_from_slice(&row128);
                active_pos.push(rel);
            } else if let Some(bias) = &self.proj.bias {
                let dst = &mut emb[rel * width..(rel + 1) * width];
                for i in 0..width {
                    dst[i] += bias[i];
                }
            }
        }
        if !active_pos.is_empty() {
            let m = active_pos.len();
            out_buf.resize(m * width, 0.0);
            self.proj
                .matmul_into(in_buf, m, q_scratch, &mut out_buf[..m * width]);
            for (idx, &rel) in active_pos.iter().enumerate() {
                let dst = &mut emb[rel * width..(rel + 1) * width];
                let src = &out_buf[idx * width..(idx + 1) * width];
                for i in 0..width {
                    dst[i] += src[i];
                }
            }
        }

        // 2) 音节槽位键（ng_sproj）：仅对 unit > 0 的位置跑投影，其余位置只加偏置
        let Some(sproj) = &self.sproj else {
            return Ok(());
        };
        in_buf.clear();
        active_pos.clear();
        for rel in 0..len {
            let p = start + rel;
            let u0 = i64::from(units[p]);
            if u0 <= 0 {
                if let Some(bias) = &sproj.bias {
                    let dst = &mut emb[rel * width..(rel + 1) * width];
                    for i in 0..width {
                        dst[i] += bias[i];
                    }
                }
                continue;
            }
            let s1 = p >= 1 && units[p - 1] > 0;
            let s2 = p >= 2 && units[p - 2] > 0;
            let u1 = if p >= 1 {
                i64::from(units[p - 1])
            } else {
                ABSENT
            };
            let u2 = if p >= 2 {
                i64::from(units[p - 2])
            } else {
                ABSENT
            };
            let kb = if s1 {
                hash_row(5, &[u1, u0], self.rows)
            } else {
                hash_row(7, &[cl1, u0], self.rows)
            };
            let kt = if s1 && s2 {
                hash_row(6, &[u2, u1, u0], self.rows)
            } else if s1 {
                hash_row(8, &[cl1, u1, u0], self.rows)
            } else {
                hash_row(9, &[cl2, cl1, u0], self.rows)
            };
            self.gather_row(codes, kb, &mut row128[..64]);
            self.gather_row(codes, kt, &mut row128[64..128]);
            in_buf.extend_from_slice(&row128);
            active_pos.push(rel);
        }
        if !active_pos.is_empty() {
            let m = active_pos.len();
            out_buf.resize(m * width, 0.0);
            sproj.matmul_into(in_buf, m, q_scratch, &mut out_buf[..m * width]);
            for (idx, &rel) in active_pos.iter().enumerate() {
                let dst = &mut emb[rel * width..(rel + 1) * width];
                let src = &out_buf[idx * width..(idx + 1) * width];
                for i in 0..width {
                    dst[i] += src[i];
                }
            }
        }
        Ok(())
    }
}
