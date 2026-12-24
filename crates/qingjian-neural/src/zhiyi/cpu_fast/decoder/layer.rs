//! 解码器的一层：因果自注意力 + 对编码器记忆的交叉注意力 + ReLU FFN，都是 pre-norm。

use std::collections::HashMap;

use candle_core::safetensors::MmapedSafetensors;

use super::super::ops::{QLinearCpu, read_f32_vec};
use crate::NeuralError;

/// 单层 pre-norm `nn.TransformerDecoderLayer`（因果自注意力 + 交叉注意力 + ReLU FFN）。
pub(super) struct DecoderLayerCpu {
    pub norm1_w: Vec<f32>,
    pub norm1_b: Vec<f32>,
    pub sa_in: QLinearCpu,
    pub sa_out: QLinearCpu,

    pub norm2_w: Vec<f32>,
    pub norm2_b: Vec<f32>,
    /// 拆分 `multihead_attn.in_proj_weight` 的前 `dim` 行，单步解码只算 Q 投影。
    pub ca_q: QLinearCpu,
    /// 拆分 `multihead_attn.in_proj_weight` 的后 `2 * dim` 行，每个上下文只算一次 K/V。
    pub ca_kv: QLinearCpu,
    pub ca_out: QLinearCpu,

    pub norm3_w: Vec<f32>,
    pub norm3_b: Vec<f32>,
    pub linear1: QLinearCpu,
    pub linear2: QLinearCpu,
    pub ffn_dim: usize,
}

impl DecoderLayerCpu {
    pub fn load(
        st: &MmapedSafetensors,
        prefix: &str,
        dim: usize,
        q4_0: &HashMap<String, Vec<usize>>,
    ) -> Result<Self, NeuralError> {
        let sa_in = QLinearCpu::load(
            st,
            &format!("{prefix}.self_attn.in_proj_weight"),
            Some(&format!("{prefix}.self_attn.in_proj_bias")),
            q4_0,
        )?;
        let sa_out = QLinearCpu::load(
            st,
            &format!("{prefix}.self_attn.out_proj.weight"),
            Some(&format!("{prefix}.self_attn.out_proj.bias")),
            q4_0,
        )?;
        let ca_w = format!("{prefix}.multihead_attn.in_proj_weight");
        let ca_b = format!("{prefix}.multihead_attn.in_proj_bias");
        let (q_rows, kv_rows): (Vec<usize>, Vec<usize>) = (0..3 * dim).partition(|&r| r < dim);
        let ca_q = QLinearCpu::load_rows(st, &ca_w, Some(&ca_b), q4_0, &q_rows)?;
        let ca_kv = QLinearCpu::load_rows(st, &ca_w, Some(&ca_b), q4_0, &kv_rows)?;
        let ca_out = QLinearCpu::load(
            st,
            &format!("{prefix}.multihead_attn.out_proj.weight"),
            Some(&format!("{prefix}.multihead_attn.out_proj.bias")),
            q4_0,
        )?;
        let linear1 = QLinearCpu::load(
            st,
            &format!("{prefix}.linear1.weight"),
            Some(&format!("{prefix}.linear1.bias")),
            q4_0,
        )?;
        let ffn_dim = linear1.weight.rows();
        let linear2 = QLinearCpu::load(
            st,
            &format!("{prefix}.linear2.weight"),
            Some(&format!("{prefix}.linear2.bias")),
            q4_0,
        )?;
        Ok(Self {
            norm1_w: read_f32_vec(st, &format!("{prefix}.norm1.weight"))?,
            norm1_b: read_f32_vec(st, &format!("{prefix}.norm1.bias"))?,
            sa_in,
            sa_out,
            norm2_w: read_f32_vec(st, &format!("{prefix}.norm2.weight"))?,
            norm2_b: read_f32_vec(st, &format!("{prefix}.norm2.bias"))?,
            ca_q,
            ca_kv,
            ca_out,
            norm3_w: read_f32_vec(st, &format!("{prefix}.norm3.weight"))?,
            norm3_b: read_f32_vec(st, &format!("{prefix}.norm3.bias"))?,
            linear1,
            linear2,
            ffn_dim,
        })
    }
}
