//! StrokeTransformer 的 candle 前向。结构对齐上游 ochwpro 的 `model.py`：
//! 输入投影（5→192）→ [CLS] 拼 + 可学习位置编码 → 3 层 pre-norm Transformer 编码器
//! （4 头注意力、FFN 384、GELU）→ 取 [CLS] 过 LayerNorm 与两层 MLP 分类头（→ 7356 类）。
//!
//! 推理总是批量为 1、序列取实际长度，不需要 padding 与注意力掩码；
//! dropout 推理无效。权重是转换脚本（`tools/ochw-convert/convert.py`）从上游
//! checkpoint 转出的 FP16 safetensors，键名保持上游 `model_state_dict` 的名字。

use std::collections::HashMap;
use std::path::Path;

use candle_core::{D, DType, Tensor};
use candle_nn::{LayerNorm, Module};

use crate::NeuralError;

/// 模型常数（上游 `StrokeTransformer` 的构造参数）。
const D_MODEL: usize = 192;
const HEADS: usize = 4;
const LAYERS: usize = 3;
const DIM_FF: usize = 384;
/// 注意力缩放 1/√head_dim（head_dim = 48）；f64::sqrt 不是 const，写死。
const SCALE: f64 = 1.0 / 6.928203230275509;

/// 一层 Transformer 编码器（pre-norm）的权重。
struct Layer {
    in_proj_w: Tensor,
    in_proj_b: Tensor,
    out_proj_w: Tensor,
    out_proj_b: Tensor,
    ff1_w: Tensor,
    ff1_b: Tensor,
    ff2_w: Tensor,
    ff2_b: Tensor,
    norm1: LayerNorm,
    norm2: LayerNorm,
}

impl Layer {
    fn load(weights: &HashMap<String, Tensor>, index: usize) -> Result<Self, NeuralError> {
        let prefix = |name: &str| {
            format!("transformer.layers.{index}.{name}")
        };
        let take = |name: String| -> Result<Tensor, NeuralError> {
            Ok(weights
                .get(&name)
                .ok_or(NeuralError::Corrupt("missing ochw weight"))?
                .to_dtype(DType::F32)?)
        };
        let take_linear = |name: String| -> Result<Tensor, NeuralError> {
            // torch 的 Linear 存 (out, in)，candle 的 matmul 要 (in, out)
            Ok(take(name)?.transpose(0, 1)?.contiguous()?)
        };
        Ok(Self {
            in_proj_w: take_linear(prefix("self_attn.in_proj_weight"))?,
            in_proj_b: take(prefix("self_attn.in_proj_bias"))?,
            out_proj_w: take_linear(prefix("self_attn.out_proj.weight"))?,
            out_proj_b: take(prefix("self_attn.out_proj.bias"))?,
            ff1_w: {
                let weight = take_linear(prefix("linear1.weight"))?;
                if weight.dim(1)? != DIM_FF {
                    return Err(NeuralError::Corrupt("bad ochw ff dims"));
                }
                weight
            },
            ff1_b: take(prefix("linear1.bias"))?,
            ff2_w: take_linear(prefix("linear2.weight"))?,
            ff2_b: take(prefix("linear2.bias"))?,
            norm1: LayerNorm::new(
                take(prefix("norm1.weight"))?,
                take(prefix("norm1.bias"))?,
                1e-5,
            ),
            norm2: LayerNorm::new(
                take(prefix("norm2.weight"))?,
                take(prefix("norm2.bias"))?,
                1e-5,
            ),
        })
    }

    /// pre-norm：`h + attn(norm1(h))`、再 `h + ffn(norm2(h))`。
    fn forward(&self, h: &Tensor) -> Result<Tensor, NeuralError> {
        let positions = h.dim(0)?;
        let normed = self.norm1.forward(h)?;
        // qkv 一起投影再拆（上游 nn.MultiheadAttention 的打包 in_proj）
        let qkv = normed
            .matmul(&self.in_proj_w)?
            .broadcast_add(&self.in_proj_b)?;
        let head_dim = D_MODEL / HEADS;
        let split = |offset: usize| -> Result<Tensor, NeuralError> {
            Ok(qkv
                .narrow(1, offset, D_MODEL)?
                .reshape((positions, HEADS, head_dim))?
                .transpose(0, 1)?
                .contiguous()?)
        };
        let q = split(0)?;
        let k = split(D_MODEL)?.transpose(1, 2)?.contiguous()?;
        let v = split(2 * D_MODEL)?;
        // 各头独立算注意力：softmax(q·kᵀ/√d)·v，再并回头维度
        let scores = (q.matmul(&k)? * SCALE)?;
        let attended = candle_nn::ops::softmax(&scores, D::Minus1)?
            .matmul(&v)?
            .transpose(0, 1)?
            .reshape((positions, D_MODEL))?;
        let attended = attended
            .matmul(&self.out_proj_w)?
            .broadcast_add(&self.out_proj_b)?;
        let h = h.add(&attended)?;
        let ff1 = self
            .norm2
            .forward(&h)?
            .matmul(&self.ff1_w)?
            .broadcast_add(&self.ff1_b)?;
        let ff = ff1.gelu()?;
        let ff = ff.matmul(&self.ff2_w)?.broadcast_add(&self.ff2_b)?;
        Ok(h.add(&ff)?)
    }
}

/// 加载好的模型，批量 1 前向。
pub(super) struct Model {
    input_proj_w: Tensor,
    input_proj_b: Tensor,
    /// 位置编码 (max_seq_len + 1, 192)：第 0 行给 [CLS]。
    positions: Tensor,
    cls: Tensor,
    layers: Vec<Layer>,
    norm: LayerNorm,
    head1_w: Tensor,
    head1_b: Tensor,
    head2_w: Tensor,
    head2_b: Tensor,
}

impl Model {
    pub fn load(path: &Path) -> Result<Self, NeuralError> {
        let device = crate::device::default_device()?;
        let weights = candle_core::safetensors::load(path, &device)?;
        let take = |name: &str| -> Result<Tensor, NeuralError> {
            Ok(weights
                .get(name)
                .ok_or(NeuralError::Corrupt("missing ochw weight"))?
                .to_dtype(DType::F32)?)
        };
        let take_linear = |name: &str| -> Result<Tensor, NeuralError> {
            Ok(take(name)?.transpose(0, 1)?.contiguous()?)
        };
        let layers = (0..LAYERS)
            .map(|index| Layer::load(&weights, index))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            input_proj_w: take_linear("input_proj.weight")?,
            input_proj_b: take("input_proj.bias")?,
            positions: take("pos_encoder.pe")?.squeeze(0)?,
            cls: take("cls_token")?.squeeze(0)?.squeeze(0)?,
            layers,
            norm: LayerNorm::new(take("norm.weight")?, take("norm.bias")?, 1e-5),
            head1_w: take_linear("classifier.1.weight")?,
            head1_b: take("classifier.1.bias")?,
            head2_w: take_linear("classifier.4.weight")?,
            head2_b: take("classifier.4.bias")?,
        })
    }

    /// 一串特征（每行 5 维）跑一遍前向，返回 7356 类的 logits。
    pub fn forward(&self, features: &[[f32; 5]]) -> Result<Vec<f32>, NeuralError> {
        let flat: Vec<f32> = features.iter().flat_map(|row| row.iter().copied()).collect();
        let length = features.len();
        let projected = Tensor::from_slice(&flat, (length, 5), self.input_proj_w.device())?
            .matmul(&self.input_proj_w)?
            .broadcast_add(&self.input_proj_b)?;
        // 拼 [CLS]（位置编码第 0 行）并整体加位置编码
        let cls_row = self.cls.add(&self.positions.get(0)?)?.unsqueeze(0)?;
        let body = projected.broadcast_add(&self.positions.narrow(0, 1, length)?)?;
        let mut h = Tensor::cat(&[cls_row, body], 0)?;
        for layer in &self.layers {
            h = layer.forward(&h)?;
        }
        // 分类头只吃 [CLS] 那一行；candle 的 matmul 要求二维，(1,192) @ (192,96) → … → (1,7356)
        let head = self
            .norm
            .forward(&h.get(0)?)?
            .unsqueeze(0)?
            .matmul(&self.head1_w)?
            .broadcast_add(&self.head1_b)?
            .gelu()?
            .matmul(&self.head2_w)?
            .broadcast_add(&self.head2_b)?
            .squeeze(0)?;
        Ok(head.to_vec1()?)
    }

    /// logits 转候选：softmax 取概率最高的前 `limit` 个类别下标。
    /// 壳会滤掉非汉字，所以传进来的 limit 要比最终候选数大（上游 demo 用 top_k*5）。
    pub fn top_candidates(&self, logits: &[f32], limit: usize) -> Vec<(usize, f32)> {
        let max = logits.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        let sum: f32 = logits.iter().map(|l| (l - max).exp()).sum();
        let mut ranked: Vec<(usize, f32)> = logits
            .iter()
            .enumerate()
            .map(|(index, logit)| (index, (logit - max).exp() / sum))
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        ranked.truncate(limit);
        ranked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use candle_core::Device;
    use qingjian_core::HANDWRITE_CANDIDATES_MAX;

    /// 随机小权重跑通前向：形状对、softmax 归一、top-k 排序正确。
    /// 位置编码要 513 行（512 + CLS），随机输入走全长更慢，这里用 20 行的截短副本。
    fn random_model(device: &Device) -> Model {
        let rand = |shape: (usize, usize)| Tensor::randn(0f32, 1f32, shape, device).unwrap();
        let vec = |n: usize| Tensor::randn(0f32, 1f32, (n,), device).unwrap();
        let layer = |_i: usize| Layer {
            in_proj_w: rand((D_MODEL, 3 * D_MODEL)),
            in_proj_b: vec(3 * D_MODEL),
            out_proj_w: rand((D_MODEL, D_MODEL)),
            out_proj_b: vec(D_MODEL),
            ff1_w: rand((D_MODEL, DIM_FF)),
            ff1_b: vec(DIM_FF),
            ff2_w: rand((DIM_FF, D_MODEL)),
            ff2_b: vec(D_MODEL),
            norm1: LayerNorm::new(
                Tensor::ones((D_MODEL,), DType::F32, device).unwrap(),
                vec(D_MODEL),
                1e-5,
            ),
            norm2: LayerNorm::new(
                Tensor::ones((D_MODEL,), DType::F32, device).unwrap(),
                vec(D_MODEL),
                1e-5,
            ),
        };
        Model {
            input_proj_w: rand((5, D_MODEL)),
            input_proj_b: vec(D_MODEL),
            positions: rand((21, D_MODEL)),
            cls: vec(D_MODEL),
            layers: (0..LAYERS).map(layer).collect(),
            norm: LayerNorm::new(
                Tensor::ones((D_MODEL,), DType::F32, device).unwrap(),
                vec(D_MODEL),
                1e-5,
            ),
            head1_w: rand((D_MODEL, D_MODEL / 2)),
            head1_b: vec(D_MODEL / 2),
            head2_w: rand((D_MODEL / 2, 7356)),
            head2_b: vec(7356),
        }
    }

    #[test]
    fn 随机权重前向形状与排序() {
        let device = Device::Cpu;
        let model = random_model(&device);
        let features: Vec<[f32; 5]> = (0..20)
            .map(|i| [i as f32 / 20.0, 0.5, 0.01, 0.01, if i % 3 == 2 { 0.0 } else { 1.0 }])
            .collect();
        let logits = model.forward(&features).unwrap();
        assert_eq!(logits.len(), 7356);
        let top = model.top_candidates(&logits, HANDWRITE_CANDIDATES_MAX);
        assert_eq!(top.len(), HANDWRITE_CANDIDATES_MAX);
        // 概率降序且和不超过 1
        assert!(top.windows(2).all(|pair| pair[0].1 >= pair[1].1));
        let total: f32 = top.iter().map(|(_, p)| p).sum();
        assert!(total > 0.0 && total <= 1.0);
    }
}
