//! 选词模型的参数档案：打包与具体模型标定相关的打分融合系数与上下文上限。
//! Core 只按档案字段运行，不认识任何具体模型名，避免调优 A 模型时波及 B 模型。

/// 到这么多音节为止算短句，位置先验按 [`ChoiceProfile::short_sentence_rank_scale`] 缩放。
const SHORT_SENTENCE_SYLLABLES: usize = 3;

/// 一款选词模型在 Core 里的打分融合与上下文参数。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChoiceProfile {
    /// 模型 log softmax 分的缩放系数（不同模型的 logit 尖锐度可能不同）。
    pub model_scale: f64,

    /// 二元语言模型分的权重（未接短语级三元模型时用）。
    pub lm_weight: f64,

    /// 短语级三元语言模型分的权重。
    pub phrase_weight: f64,

    /// 中文候选位置先验的权重。
    pub rank_weight: f64,

    /// 整句候选的语言模型分与位置先验缩放。
    pub sentence_terms_scale: f64,

    /// 整句候选位置先验的独立缩放；`None` 时沿用 [`Self::sentence_terms_scale`]。
    /// 解码器整句模型（词图首位不含模型意见）可单独压低整句位置先验，不误伤词级先验与个人学习。
    pub sentence_rank_scale: Option<f64>,

    /// 三个音节以内（`SHORT_SENTENCE_SYLLABLES`）的整句用的位置先验缩放；`None` 时与长句相同。
    /// 短句能给模型的线索少，同音候选的模型分很接近，词图的先后（带着词频与个人学习）更可靠。
    pub short_sentence_rank_scale: Option<f64>,

    /// 英文候选位置先验的权重。
    pub english_rank_weight: f64,

    /// 整句字分布在词图里的默认权重。
    pub emission_weight: f64,

    /// 字分布里一个字的最低分（字表外、概率极小的字按它算）。
    pub emission_floor: f64,

    /// 读音被敲错边、模糊音改过的字在字分布里固定扣的分（乘权重前）。
    pub altered_emission: f64,

    /// 该模型支持的中文上文最大字符数（准确档也以此为顶，省电 / 均衡档不超过此值）。
    pub max_context_chars: usize,
}

impl ChoiceProfile {
    /// `syllables` 个音节的整句候选，位置先验该乘的缩放。
    pub(super) fn sentence_prior_scale(&self, syllables: usize) -> f64 {
        let long = self
            .sentence_rank_scale
            .unwrap_or(self.sentence_terms_scale);
        if syllables <= SHORT_SENTENCE_SYLLABLES {
            self.short_sentence_rank_scale.unwrap_or(long)
        } else {
            long
        }
    }
}

impl Default for ChoiceProfile {
    fn default() -> Self {
        Self {
            model_scale: 1.0,
            lm_weight: 1.0,
            phrase_weight: 1.0,
            rank_weight: 1.0,
            sentence_terms_scale: 0.5,
            sentence_rank_scale: None,
            short_sentence_rank_scale: None,
            english_rank_weight: 0.2,
            emission_weight: 0.5,
            emission_floor: -12.0,
            altered_emission: -4.0,
            max_context_chars: 128,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_sentences_use_their_own_prior_scale() {
        let profile = ChoiceProfile {
            sentence_terms_scale: 0.45,
            sentence_rank_scale: Some(0.12),
            short_sentence_rank_scale: Some(0.7),
            ..ChoiceProfile::default()
        };
        assert_eq!(profile.sentence_prior_scale(3), 0.7);
        assert_eq!(profile.sentence_prior_scale(4), 0.12);
    }

    #[test]
    fn unset_scales_fall_back_to_the_shared_one() {
        let profile = ChoiceProfile::default();
        assert_eq!(
            profile.sentence_prior_scale(2),
            profile.sentence_terms_scale
        );
        assert_eq!(
            profile.sentence_prior_scale(8),
            profile.sentence_terms_scale
        );
    }
}
