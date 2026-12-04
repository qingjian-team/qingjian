//! 知意 safetensors 模型的纯 Rust CPU SIMD 快路径：
//! - 使用按行对称 int8 矩阵乘（ARMv8.6 `i8mm` / ARM64 `dotprod` / x86_64 AVX-512 VNNI & AVX2）与专用推理线程池；
//! - `tok_embeddings`、`char_emb`、`ngram.codes` 均保留在 mmap 映射里按行零拷贝直读，大幅压低常驻内存与冷启动；
//! - 支持 `prefix_mask` 上下文前缀 KV 缓存（2 槽 LRU；未命中时单次全序列前向顺带填缓存，命中时只算后缀）；
//! - 支持 `compose` 字音白名单行剪枝（每音节只算读得出的几十行字向量点积）；
//! - 统一支持 1.4V2-Long-L12（含独立 `p2c_head`）、zhen-feather-1121/1127、ml-flash-1130、ml-pumpkin-1202。

mod ngram;
mod ops;
mod q8_row;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use candle_core::safetensors::MmapedSafetensors;
use serde::Deserialize;

use super::forward::Forward;
use super::input::Sequence;
use super::read_json;
use crate::NeuralError;
use crate::hanzhang::{dot_f32, gelu_erf_inplace, run_in_pool};
use ngram::NGramCpu;
use ops::{
    MmapTable, QLinearCpu, apply_rope_heads, attend_into, build_rope_table, geglu_erf_into,
    layer_norm_rows, read_f32_vec, read_i32_vec, split_qkv,
};
use q8_row::QuantScratch;

const INITIAL_ROPE_LEN: usize = 512;
const PREFIX_CACHE_SLOTS: usize = 2;

/// 逐层前缀 KV 缓存（每层 `(k, v)`）。
type KvLayers = Vec<(Vec<f32>, Vec<f32>)>;

#[derive(Deserialize)]
struct Config {
    encoder: EncoderConfig,
    head: HeadConfig,
    #[serde(default)]
    prefix_mask: bool,
    #[serde(default)]
    shared_head: bool,
    #[serde(default)]
    compact: bool,
    #[serde(default)]
    tokens: TokensConfig,
    #[serde(default)]
    ngram: Option<NGramConfig>,
    #[serde(default)]
    q4_0: HashMap<String, Vec<usize>>,
}

#[derive(Deserialize)]
struct EncoderConfig {
    layer_types: Vec<String>,
    hidden_size: usize,
    intermediate_size: usize,
    #[serde(default)]
    head_count: usize,
    #[serde(default = "default_window")]
    sliding_window: usize,
    #[serde(default = "default_rope_theta")]
    rope_theta: f64,
    #[serde(default = "default_eps")]
    layer_norm_epsilon: f32,
}

#[derive(Deserialize)]
struct HeadConfig {
    block_count: usize,
    #[serde(default = "default_eps")]
    layer_norm_epsilon: f32,
}

#[derive(Deserialize)]
struct TokensConfig {
    #[serde(default = "default_sep")]
    sep: u32,
}

impl Default for TokensConfig {
    fn default() -> Self {
        Self { sep: default_sep() }
    }
}

#[derive(Deserialize)]
struct NGramConfig {
    rows: i64,
}

fn default_window() -> usize {
    64
}
fn default_rope_theta() -> f64 {
    160_000.0
}
fn default_eps() -> f32 {
    1e-5
}
fn default_sep() -> u32 {
    1
}

struct EncoderLayerCpu {
    attn_norm: Option<Vec<f32>>,
    wqkv: QLinearCpu,
    wo: QLinearCpu,
    mlp_norm: Vec<f32>,
    wi: QLinearCpu,
    mlp_wo: QLinearCpu,
    sliding: bool,
}

struct HeadLayerCpu {
    norm1_w: Vec<f32>,
    norm1_b: Vec<f32>,
    in_proj: QLinearCpu,
    out_proj: QLinearCpu,
    norm2_w: Vec<f32>,
    norm2_b: Vec<f32>,
    linear1: QLinearCpu,
    linear2: QLinearCpu,
    ffn_dim: usize,
}

struct ComposeHeadCpu {
    /// 非共用头（1.4V2-Long-L12）的独立 `p2c_head` 层；共用头为空。
    p2c_layers: Vec<HeadLayerCpu>,
    out_norm_w: Vec<f32>,
    out_norm_b: Vec<f32>,
    out_linear: QLinearCpu,
    char_emb: MmapTable,
    char_bias: Vec<f32>,
}

/// 缓存一段上文前缀 `<bos> ... <eos>` 在编码器与选词头各层的 `(K, V)`（均为 `[heads, prefix_len, head_dim]`）。
struct CachedPrefix {
    ids: Vec<u32>,
    enc_kv: Vec<(Vec<f32>, Vec<f32>)>,
    head_kv: Vec<(Vec<f32>, Vec<f32>)>,
}

/// 跨次调用复用的工作缓冲与前缀缓存。
struct CpuState {
    rope_len: usize,
    rope_cos: Vec<f32>,
    rope_sin: Vec<f32>,

    x: Vec<f32>,
    norm: Vec<f32>,
    qkv: Vec<f32>,
    q: Vec<f32>,
    k: Vec<f32>,
    v: Vec<f32>,
    attn_out: Vec<f32>,
    proj_out: Vec<f32>,
    mlp_in: Vec<f32>,
    mlp_act: Vec<f32>,
    scores: Vec<f32>,
    q_scratch: QuantScratch,
    ng_in: Vec<f32>,
    ng_out: Vec<f32>,
    ng_active: Vec<usize>,
    row_scratch: Vec<f32>,

    /// 2 槽 LRU：常见场景下槽 0 存 `compose` 上文（带前缀），槽 1 存 `score` 上文。
    prefix_cache: Vec<CachedPrefix>,
}

impl CpuState {
    fn new(head_dim: usize, rope_theta: f64, width: usize) -> Self {
        let (rope_cos, rope_sin) = build_rope_table(INITIAL_ROPE_LEN, head_dim, rope_theta);
        Self {
            rope_len: INITIAL_ROPE_LEN,
            rope_cos,
            rope_sin,
            x: Vec::new(),
            norm: Vec::new(),
            qkv: Vec::new(),
            q: Vec::new(),
            k: Vec::new(),
            v: Vec::new(),
            attn_out: Vec::new(),
            proj_out: Vec::new(),
            mlp_in: Vec::new(),
            mlp_act: Vec::new(),
            scores: Vec::new(),
            q_scratch: QuantScratch::default(),
            ng_in: Vec::new(),
            ng_out: Vec::new(),
            ng_active: Vec::new(),
            row_scratch: vec![0f32; width],
            prefix_cache: Vec::with_capacity(PREFIX_CACHE_SLOTS),
        }
    }

    fn ensure_rope(&mut self, needed: usize, head_dim: usize, rope_theta: f64) {
        if needed <= self.rope_len {
            return;
        }
        let next = needed.next_power_of_two();
        let (cos, sin) = build_rope_table(next, head_dim, rope_theta);
        self.rope_cos = cos;
        self.rope_sin = sin;
        self.rope_len = next;
    }
}

pub(super) struct CpuForward {
    st: MmapedSafetensors,
    tok_emb: MmapTable,
    vocab_remap: Vec<u32>,
    unit_emb: MmapTable,
    tone_emb: Option<Vec<f32>>,
    cand_emb: Option<Vec<f32>>,
    ngram: Option<NGramCpu>,
    emb_norm: Vec<f32>,
    layers: Vec<EncoderLayerCpu>,
    final_norm: Vec<f32>,
    type_emb_choice: Vec<f32>,
    type_emb_p2c: Option<Vec<f32>>,
    choice_head: Vec<HeadLayerCpu>,
    scorer_norm_w: Vec<f32>,
    scorer_norm_b: Vec<f32>,
    scorer_hidden: QLinearCpu,
    scorer_out_w: Vec<f32>,
    scorer_out_b: f32,
    compose: Option<ComposeHeadCpu>,

    width: usize,
    intermediate: usize,
    heads: usize,
    head_dim: usize,
    window: usize,
    rope_theta: f64,
    eps: f32,
    head_eps: f32,
    prefix_mask: bool,
    shared_head: bool,
    sep_token: u32,

    state: Mutex<CpuState>,
}

/// 从 `[heads, len, head_dim]` 的完整 K/V 里提取前 `prefix_len` 位置的 `[heads, prefix_len, head_dim]` 切片。
fn extract_prefix_kv(
    k: &[f32],
    v: &[f32],
    heads: usize,
    total_len: usize,
    prefix_len: usize,
    head_dim: usize,
) -> (Vec<f32>, Vec<f32>) {
    let mut pk = Vec::with_capacity(heads * prefix_len * head_dim);
    let mut pv = Vec::with_capacity(heads * prefix_len * head_dim);
    let take = prefix_len * head_dim;
    for h in 0..heads {
        let base = h * total_len * head_dim;
        pk.extend_from_slice(&k[base..base + take]);
        pv.extend_from_slice(&v[base..base + take]);
    }
    (pk, pv)
}

impl CpuForward {
    pub fn load(dir: &Path) -> Result<Self, NeuralError> {
        let config: Config = read_json(&dir.join("config.json"))?;
        let st_path = dir.join("model.safetensors");
        // SAFETY: 模型文件在运行期间只读不改；`MmapedSafetensors` 随结构体一起存活。
        let st = unsafe { MmapedSafetensors::new(&st_path)? };

        let width = config.encoder.hidden_size;
        let intermediate = config.encoder.intermediate_size;
        let heads = if config.encoder.head_count > 0 {
            config.encoder.head_count
        } else {
            width / 64
        };
        if heads == 0 || !width.is_multiple_of(heads) {
            return Err(NeuralError::Corrupt("invalid encoder head configuration"));
        }
        let head_dim = width / heads;
        let q4_0 = &config.q4_0;

        let tok_emb = MmapTable::open(&st, "encoder.embeddings.tok_embeddings.weight", q4_0)?;
        let vocab_remap = if st.get("vocab_remap").is_ok() {
            read_i32_vec(&st, "vocab_remap")?
                .into_iter()
                .map(|v| v as u32)
                .collect()
        } else {
            Vec::new()
        };
        let unit_emb = MmapTable::open(&st, "unit_emb.weight", q4_0)?;
        let tone_emb = (st.get("tone_emb.weight").is_ok())
            .then(|| read_f32_vec(&st, "tone_emb.weight"))
            .transpose()?;
        let cand_emb = (config.compact || st.get("cand_emb").is_ok())
            .then(|| {
                st.get("cand_emb")
                    .ok()
                    .map(|_| read_f32_vec(&st, "cand_emb"))
            })
            .flatten()
            .transpose()?;
        let ngram = match &config.ngram {
            Some(ng) => NGramCpu::load(&st, ng.rows, config.tokens.sep, q4_0)?,
            None => None,
        };

        let emb_norm = read_f32_vec(&st, "encoder.embeddings.norm.weight")?;
        let final_norm = read_f32_vec(&st, "encoder.final_norm.weight")?;

        let (layers, choice_head, scorer_hidden, compose) = run_in_pool(|| {
            let mut layers = Vec::with_capacity(config.encoder.layer_types.len());
            for (i, kind) in config.encoder.layer_types.iter().enumerate() {
                let p = format!("encoder.layers.{i}");
                layers.push(EncoderLayerCpu {
                    attn_norm: (i > 0)
                        .then(|| read_f32_vec(&st, &format!("{p}.attn_norm.weight")))
                        .transpose()?,
                    wqkv: QLinearCpu::load(&st, &format!("{p}.attn.Wqkv.weight"), None, q4_0)?,
                    wo: QLinearCpu::load(&st, &format!("{p}.attn.Wo.weight"), None, q4_0)?,
                    mlp_norm: read_f32_vec(&st, &format!("{p}.mlp_norm.weight"))?,
                    wi: QLinearCpu::load(&st, &format!("{p}.mlp.Wi.weight"), None, q4_0)?,
                    mlp_wo: QLinearCpu::load(&st, &format!("{p}.mlp.Wo.weight"), None, q4_0)?,
                    sliding: kind == "sliding_attention",
                });
            }

            let mut choice_head = Vec::with_capacity(config.head.block_count);
            for i in 0..config.head.block_count {
                choice_head.push(load_head_layer(&st, &format!("head.layers.{i}"), q4_0)?);
            }

            let scorer_hidden =
                QLinearCpu::load(&st, "scorer.1.weight", Some("scorer.1.bias"), q4_0)?;

            let has_p2c = st.get("p2c_head.layers.0.norm1.weight").is_ok();
            let has_out = st.get("out.1.weight").is_ok() && st.get("char_emb.weight").is_ok();
            let compose = if has_out && (config.shared_head || has_p2c) {
                let mut p2c_layers = Vec::new();
                if !config.shared_head && has_p2c {
                    for i in 0..config.head.block_count {
                        p2c_layers.push(load_head_layer(
                            &st,
                            &format!("p2c_head.layers.{i}"),
                            q4_0,
                        )?);
                    }
                }
                Some(ComposeHeadCpu {
                    p2c_layers,
                    out_norm_w: read_f32_vec(&st, "out.0.weight")?,
                    out_norm_b: read_f32_vec(&st, "out.0.bias")?,
                    out_linear: QLinearCpu::load(&st, "out.1.weight", Some("out.1.bias"), q4_0)?,
                    char_emb: MmapTable::open(&st, "char_emb.weight", q4_0)?,
                    char_bias: read_f32_vec(&st, "char_bias")?,
                })
            } else {
                None
            };

            Ok::<_, NeuralError>((layers, choice_head, scorer_hidden, compose))
        })?;

        let type_emb_all = read_f32_vec(&st, "type_emb.weight")?;
        if type_emb_all.len() < width {
            return Err(NeuralError::Corrupt("type_emb.weight too short"));
        }
        let type_emb_choice = type_emb_all[..width].to_vec();
        let type_emb_p2c =
            (type_emb_all.len() >= 2 * width).then(|| type_emb_all[width..2 * width].to_vec());

        let scorer_norm_w = read_f32_vec(&st, "scorer.0.weight")?;
        let scorer_norm_b = read_f32_vec(&st, "scorer.0.bias")?;
        let scorer_out_w = read_f32_vec(&st, "scorer.3.weight")?;
        let scorer_out_b = read_f32_vec(&st, "scorer.3.bias")?
            .first()
            .copied()
            .unwrap_or(0.0);

        let state = Mutex::new(CpuState::new(head_dim, config.encoder.rope_theta, width));
        Ok(Self {
            st,
            tok_emb,
            vocab_remap,
            unit_emb,
            tone_emb,
            cand_emb,
            ngram,
            emb_norm,
            layers,
            final_norm,
            type_emb_choice,
            type_emb_p2c,
            choice_head,
            scorer_norm_w,
            scorer_norm_b,
            scorer_hidden,
            scorer_out_w,
            scorer_out_b,
            compose,
            width,
            intermediate,
            heads,
            head_dim,
            window: config.encoder.sliding_window,
            rope_theta: config.encoder.rope_theta,
            eps: config.encoder.layer_norm_epsilon,
            head_eps: config.head.layer_norm_epsilon,
            prefix_mask: config.prefix_mask,
            shared_head: config.shared_head,
            sep_token: config.tokens.sep,
            state,
        })
    }

    /// 构造 `[start..start + len]` 段的嵌入并做 `emb_norm`，写到 `state.x[..len * width]`。
    fn embed_range(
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
    fn run_encoder(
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

    /// 跑选词头或 `p2c_head` 各层（原地更新 `state.x[..len * width]`）。
    #[allow(clippy::too_many_arguments)]
    fn run_head_layers(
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
    fn forward_choice_head(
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

    fn run_compose_readout(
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

impl Forward for CpuForward {
    fn logits(&self, sequence: &Sequence) -> Result<Vec<f32>, NeuralError> {
        run_in_pool(|| {
            let mut guard = self
                .state
                .lock()
                .map_err(|_| NeuralError::Corrupt("zhiyi cpu state poisoned"))?;
            let state = &mut *guard;
            let (base_pos, _) = self.forward_choice_head(sequence, state)?;
            let m = sequence.markers.len();
            if m == 0 {
                return Ok(Vec::new());
            }
            let w = self.width;
            state.proj_out.resize(m * w, 0.0);
            for (idx, &pos) in sequence.markers.iter().enumerate() {
                let rel = (pos as usize)
                    .checked_sub(base_pos)
                    .ok_or(NeuralError::Corrupt("marker position outside hidden slice"))?;
                state.proj_out[idx * w..(idx + 1) * w]
                    .copy_from_slice(&state.x[rel * w..(rel + 1) * w]);
            }
            state.norm.resize(m * w, 0.0);
            layer_norm_rows(
                &state.proj_out,
                m,
                w,
                &self.scorer_norm_w,
                Some(&self.scorer_norm_b),
                self.head_eps,
                &mut state.norm,
            );
            state.attn_out.resize(m * w, 0.0);
            self.scorer_hidden.matmul_into(
                &state.norm[..m * w],
                m,
                &mut state.q_scratch,
                &mut state.attn_out[..m * w],
            );
            gelu_erf_inplace(&mut state.attn_out[..m * w]);
            let mut scores = Vec::with_capacity(m);
            for idx in 0..m {
                let row = &state.attn_out[idx * w..(idx + 1) * w];
                scores.push(dot_f32(row, &self.scorer_out_w) + self.scorer_out_b);
            }
            Ok(scores)
        })
    }

    fn char_logits(&self, sequence: &Sequence) -> Result<Option<Vec<Vec<f32>>>, NeuralError> {
        self.char_logits_masked(sequence, &[])
    }

    fn char_logits_masked(
        &self,
        sequence: &Sequence,
        allowed: &[Option<&[u32]>],
    ) -> Result<Option<Vec<Vec<f32>>>, NeuralError> {
        let Some(compose) = &self.compose else {
            return Ok(None);
        };
        let slots: Vec<u32> = (0..sequence.units.len() as u32)
            .filter(|&i| sequence.units[i as usize] != 0)
            .collect();
        if slots.is_empty() {
            return Ok(None);
        }
        run_in_pool(|| {
            let mut state = self
                .state
                .lock()
                .map_err(|_| NeuralError::Corrupt("zhiyi cpu state poisoned"))?;
            let filter = (!allowed.is_empty()).then_some(allowed);
            let rows = self.run_compose_readout(compose, sequence, &slots, filter, &mut state)?;
            Ok(Some(rows))
        })
    }

    fn uses_compose_prefix(&self) -> bool {
        true
    }
}

fn load_head_layer(
    st: &MmapedSafetensors,
    prefix: &str,
    q4_0: &HashMap<String, Vec<usize>>,
) -> Result<HeadLayerCpu, NeuralError> {
    let linear1 = QLinearCpu::load(
        st,
        &format!("{prefix}.linear1.weight"),
        Some(&format!("{prefix}.linear1.bias")),
        q4_0,
    )?;
    let ffn_dim = linear1.weight.rows();
    Ok(HeadLayerCpu {
        norm1_w: read_f32_vec(st, &format!("{prefix}.norm1.weight"))?,
        norm1_b: read_f32_vec(st, &format!("{prefix}.norm1.bias"))?,
        in_proj: QLinearCpu::load(
            st,
            &format!("{prefix}.self_attn.in_proj_weight"),
            Some(&format!("{prefix}.self_attn.in_proj_bias")),
            q4_0,
        )?,
        out_proj: QLinearCpu::load(
            st,
            &format!("{prefix}.self_attn.out_proj.weight"),
            Some(&format!("{prefix}.self_attn.out_proj.bias")),
            q4_0,
        )?,
        norm2_w: read_f32_vec(st, &format!("{prefix}.norm2.weight"))?,
        norm2_b: read_f32_vec(st, &format!("{prefix}.norm2.bias"))?,
        linear1,
        linear2: QLinearCpu::load(
            st,
            &format!("{prefix}.linear2.weight"),
            Some(&format!("{prefix}.linear2.bias")),
            q4_0,
        )?,
        ffn_dim,
    })
}
