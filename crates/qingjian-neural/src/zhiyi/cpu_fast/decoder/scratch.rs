//! 解码器跨步、跨句复用的工作缓冲与增量自注意力 KV 缓存。

use super::super::q8_row::QuantScratch;

/// 跨步复用的解码器工作缓冲与增量自注意力 KV 缓存。
#[derive(Default)]
pub(in crate::zhiyi::cpu_fast) struct DecoderScratch {
    pub mem_proj: Vec<f32>,
    pub mem: Vec<f32>,
    pub ca_kv_buf: Vec<f32>,

    pub x: Vec<f32>,
    pub tok_emb_buf: Vec<f32>,
    pub norm: Vec<f32>,
    pub qkv: Vec<f32>,
    pub attn_out: Vec<f32>,
    pub proj_out: Vec<f32>,
    pub ffn: Vec<f32>,
    pub out_hid: Vec<f32>,
    pub logits: Vec<f32>,
    pub scores: Vec<f32>,
    pub q_scratch: QuantScratch,

    /// 双缓冲自注意力 KV 缓存，布局 `[layers, beams, heads, max_pos, head_dim]`。
    pub kv_k_a: Vec<f32>,
    pub kv_v_a: Vec<f32>,
    pub kv_k_b: Vec<f32>,
    pub kv_v_b: Vec<f32>,
    pub kv_flip: bool,
    pub kv_max_beams: usize,
    pub kv_max_pos: usize,
}

impl DecoderScratch {
    /// 开始一句新的束搜索：按层数、束宽、头数与最多步数备好自注意力 KV 缓存。
    pub fn reset_kv(
        &mut self,
        layers: usize,
        max_beams: usize,
        heads: usize,
        max_pos: usize,
        hd: usize,
    ) {
        let total = layers * max_beams * heads * max_pos * hd;
        self.kv_k_a.resize(total, 0.0);
        self.kv_v_a.resize(total, 0.0);
        self.kv_k_b.resize(total, 0.0);
        self.kv_v_b.resize(total, 0.0);
        self.kv_flip = false;
        self.kv_max_beams = max_beams;
        self.kv_max_pos = max_pos;
    }
}
