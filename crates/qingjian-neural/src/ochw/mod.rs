//! 手写识别模型 ochwpro（StrokeTransformer，github.com/ximeiorg/ochwpro），
//! CASIA-OLHWDB 离线手写数据训练（Apache-2.0 模型卡；再分发条款发布前按设计文档确认一次）。
//!
//! 单字分类：7356 类汉字，1.72M 参数，FP16 safetensors 随 HAP 打包
//! （转换脚本 `tools/ochw-convert/convert.py`）。壳在进手写面板时加载一次，
//! 之后每抬笔把累计笔迹交进来，返回按置信度排序的候选字。叠写（多字 DP 切分）是二期。

mod feature;
mod model;
mod vocab;

use vocab::is_usable;

use std::path::Path;

use qingjian_core::{
    HandwritingRecognizer, Stroke, StrokeCandidate, HANDWRITE_CANDIDATES_MAX,
};

use crate::NeuralError;
use model::Model;
use vocab::CharIndex;

/// 加载好的手写识别模型。
pub struct OchwRecognizer {
    model: Model,
    chars: CharIndex,
}

impl OchwRecognizer {
    /// `model` 是 FP16 safetensors（`ochw_model_fp16.safetensors`），`vocab` 是 `char_index.json`。
    pub fn load(model: &Path, vocab: &Path) -> Result<Self, NeuralError> {
        Ok(Self {
            model: Model::load(model)?,
            chars: vocab::load(vocab)?,
        })
    }

    fn recognize_impl(&mut self, strokes: &[Stroke]) -> Result<Vec<StrokeCandidate>, NeuralError> {
        let features = feature::strokes_to_features(strokes);
        if features.is_empty() {
            return Ok(Vec::new());
        }
        let logits = self.model.forward(&features)?;
        // 多取几倍再滤杂符号，滤完才截断到 8 条（同上游 demo 的 top_k*5 口径）。
        let pool = self
            .model
            .top_candidates(&logits, HANDWRITE_CANDIDATES_MAX * 5);
        Ok(pool
            .iter()
            .filter_map(|&(index, confidence)| {
                let ch = self.chars.char_at(index)?;
                is_usable(ch).then_some(StrokeCandidate { ch, confidence })
            })
            .take(HANDWRITE_CANDIDATES_MAX)
            .collect())
    }
}

impl HandwritingRecognizer for OchwRecognizer {
    fn available(&self) -> bool {
        true
    }

    fn recognize(&mut self, strokes: &[Stroke]) -> Vec<StrokeCandidate> {
        // 识别失败（权重或形状对不上）当没有候选，不把书写面板打断
        self.recognize_impl(strokes).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// assets 里的真权重（没转出来就跳过：模型文件不进仓库时其余测试照跑）。
    fn recognizer() -> Option<OchwRecognizer> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets/handwriting");
        let model = root.join("ochw_model_fp16.safetensors");
        let vocab = root.join("char_index.json");
        if !model.exists() || !vocab.exists() {
            return None;
        }
        Some(OchwRecognizer::load(&model, &vocab).unwrap())
    }

    /// 真权重端到端：下采样 + 非汉字过滤后，候选全是汉字且按置信度排。
    /// 合成的横平竖直笔画不在训练分布里，top-1 不该强求正是写下的那个字，
    /// 但必须是形近汉字，不能冒出符号（过滤前「十」会认成 '+'、「口」认成 '∵'）。
    #[test]
    fn 真权重候选是汉字且有序() {
        let Some(mut recognizer) = recognizer() else {
            return;
        };
        let line = |from: (f32, f32), to: (f32, f32)| -> Stroke {
            Stroke {
                points: (0..16)
                    .map(|i| {
                        let t = i as f32 / 15.0;
                        (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
                    })
                    .collect(),
            }
        };
        let cases: Vec<(&str, char, Vec<Stroke>)> = vec![
            (
                "十",
                '十',
                vec![
                    line((10.0, 50.0), (90.0, 50.0)),
                    line((50.0, 10.0), (50.0, 90.0)),
                ],
            ),
            (
                "口",
                '了',
                vec![
                    line((20.0, 20.0), (80.0, 20.0)),
                    line((80.0, 20.0), (80.0, 80.0)),
                    line((80.0, 80.0), (20.0, 80.0)),
                    line((20.0, 80.0), (20.0, 20.0)),
                ],
            ),
            (
                "人",
                '八',
                vec![
                    line((50.0, 20.0), (20.0, 80.0)),
                    line((48.0, 30.0), (80.0, 80.0)),
                ],
            ),
        ];
        for (name, top1, strokes) in cases {
            let candidates = recognizer.recognize(&strokes);
            assert!(!candidates.is_empty(), "{name} 无候选");
            assert_eq!(candidates[0].ch, top1, "{name} top-1 与参考不一致");
            assert!(
                candidates.iter().all(|c| is_usable(c.ch)),
                "{name} 候选混进了杂符号"
            );
            assert!(
                candidates.windows(2).all(|w| w[0].confidence >= w[1].confidence),
                "{name} 候选没按置信度排"
            );
        }

        // 数字 / 字母类不能被滤掉：字表里本来就有，模型也训练过（2026-12-01 回归）
        let vertical = vec![Stroke {
            points: (0..8)
                .map(|i| (50.0, 20.0 + i as f32 * 60.0 / 7.0))
                .collect(),
        }];
        let candidates = recognizer.recognize(&vertical);
        assert_eq!(candidates[0].ch, '1', "一竖应认出数字 1");
        assert!(
            candidates.iter().any(|c| c.ch.is_ascii_alphanumeric()),
            "候选应包含数字或字母"
        );
    }
}
