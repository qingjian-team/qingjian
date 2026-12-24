//! 知意的整句解码器（纯 Rust CPU SIMD）：4 层自回归解码器看着整句编码器的输出，按音节约束做束搜索，直接写出整句。
//! 模型包里同一套权重还能预测下一词，青简不用，没有加载。

mod layer;
mod memory;
mod scratch;
mod search;
mod step;
mod vocab;

use std::collections::HashMap;
use std::path::Path;

use candle_core::safetensors::MmapedSafetensors;

use super::config::{NextWordConfig, default_compose_max_positions};
use super::ops::{QLinearCpu, read_f32_vec};
use crate::NeuralError;
use layer::DecoderLayerCpu;
use vocab::ComposeVocab;

use memory::MemoryKv;
pub(super) use scratch::DecoderScratch;

/// 编码器的词嵌入表，解码器读出也用它。
const TOKEN_TABLE: &str = "encoder.embeddings.tok_embeddings.weight";

pub(super) struct DecoderCpu {
    dim: usize,
    enc_width: usize,
    heads: usize,
    head_dim: usize,
    eps: f32,
    /// 一句最多几步（词元数加结尾）。
    max_steps: usize,

    mem_in_lin: QLinearCpu,
    mem_in_norm_w: Vec<f32>,
    mem_in_norm_b: Vec<f32>,

    tok_in: QLinearCpu,
    /// 整句生成第 0 步的输入。
    start: Vec<f32>,
    /// 每步加上「下一个要写的音节」在编码器里的状态。
    slot_in: QLinearCpu,
    pos_emb: Vec<f32>,

    layers: Vec<DecoderLayerCpu>,

    out_norm_w: Vec<f32>,
    out_norm_b: Vec<f32>,
    out_lin: QLinearCpu,
    /// 只留 [`ComposeVocab`] 那些行的读出矩阵：整句只写简体汉字，全词表算一遍白费一半以上。
    readout: QLinearCpu,

    vocab: ComposeVocab,
}

impl DecoderCpu {
    /// 模型包带不带整句解码器的权重；别的知意模型也有解码器，但只会预测下一词。
    pub fn available(st: &MmapedSafetensors) -> bool {
        st.get("next.start_comp").is_ok() && st.get("next.slot_in.weight").is_ok()
    }

    pub fn load(
        dir: &Path,
        st: &MmapedSafetensors,
        cfg: &NextWordConfig,
        enc_width: usize,
        q4_0: &HashMap<String, Vec<usize>>,
    ) -> Result<Self, NeuralError> {
        if !cfg.rows_are_tokens {
            return Err(NeuralError::Corrupt(
                "decoder requires rows_are_tokens=true",
            ));
        }
        let (dim, heads) = (cfg.dim, cfg.head_count);
        if heads == 0 || !dim.is_multiple_of(heads) {
            return Err(NeuralError::Corrupt("invalid decoder head configuration"));
        }
        let linear = |name: &str| {
            QLinearCpu::load(
                st,
                &format!("{name}.weight"),
                Some(&format!("{name}.bias")),
                q4_0,
            )
        };
        let vocab = ComposeVocab::load(dir, cfg.end_row)?;
        let pos_emb = read_f32_vec(st, "next.pos.weight")?;
        Ok(Self {
            dim,
            enc_width,
            heads,
            head_dim: dim / heads,
            eps: cfg.layer_norm_epsilon,
            max_steps: cfg
                .compose
                .as_ref()
                .map_or_else(default_compose_max_positions, |c| c.max_positions)
                .min(pos_emb.len() / dim),
            mem_in_lin: linear("next.mem_in.0")?,
            mem_in_norm_w: read_f32_vec(st, "next.mem_in.1.weight")?,
            mem_in_norm_b: read_f32_vec(st, "next.mem_in.1.bias")?,
            tok_in: linear("next.tok_in")?,
            start: read_f32_vec(st, "next.start_comp")?,
            slot_in: linear("next.slot_in")?,
            pos_emb,
            layers: (0..cfg.block_count)
                .map(|i| DecoderLayerCpu::load(st, &format!("next.layers.{i}"), dim, q4_0))
                .collect::<Result<_, _>>()?,
            out_norm_w: read_f32_vec(st, "next.out.0.weight")?,
            out_norm_b: read_f32_vec(st, "next.out.0.bias")?,
            out_lin: linear("next.out.1")?,
            readout: QLinearCpu::load_rows(
                st,
                TOKEN_TABLE,
                Some("next.bias"),
                q4_0,
                vocab.token_ids(),
            )?,
            vocab,
        })
    }
}
