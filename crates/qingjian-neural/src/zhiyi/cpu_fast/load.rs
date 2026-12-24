//! 从 safetensors 模型目录装出 CPU 快路径：读配置、量化各层权重、建 RoPE 表与推理线程池。

use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;

use candle_core::safetensors::MmapedSafetensors;

use super::config::Config;
use super::decoder::DecoderCpu;
use super::ngram::NGramCpu;
use super::ops::{MmapTable, QLinearCpu, read_f32_vec, read_i32_vec};
use super::{ComposeHeadCpu, CpuForward, CpuState, EncoderLayerCpu, HeadLayerCpu};
use crate::NeuralError;
use crate::hanzhang::run_in_pool;
use crate::zhiyi::read_json;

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
        let decoder_cfg = config
            .next_word
            .as_ref()
            .filter(|_| config.next_word_decoder && DecoderCpu::available(&st));
        let ngram = match &config.ngram {
            Some(ng) => NGramCpu::load(&st, ng, config.tokens.sep, decoder_cfg, q4_0)?,
            None => None,
        };

        let emb_norm = read_f32_vec(&st, "encoder.embeddings.norm.weight")?;
        let final_norm = read_f32_vec(&st, "encoder.final_norm.weight")?;

        let (layers, choice_head, scorer_hidden, compose, decoder) = run_in_pool(|| {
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

            let decoder = decoder_cfg
                .map(|cfg| DecoderCpu::load(dir, &st, cfg, width, q4_0))
                .transpose()?;

            Ok::<_, NeuralError>((layers, choice_head, scorer_hidden, compose, decoder))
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
            decoder,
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
}

pub(super) fn load_head_layer(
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
