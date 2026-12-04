use qingjian_core::sentence::{GenerationMode, SentenceScorer};

use super::{CharScorer, P2c};

/// 有一条路径带字表外的字就整批不打：那个字只能当 `<unk>` 算，分低得离谱，重排会把它所在的路径一律压下去
///（通变的字表没有 嗯，`enen` 永远排成 恩恩）。不打分时调用方保留静态排序。
fn all_known(scorer: &CharScorer, texts: &[&str]) -> bool {
    texts.iter().all(|t| scorer.vocab().knows(t))
}

/// 字级模型：条件是光标前文，忽略按键。
impl SentenceScorer for CharScorer {
    fn score(&self, context: &str, _keys: &str, texts: &[&str]) -> Vec<f64> {
        if !all_known(self, texts) {
            return Vec::new();
        }
        match CharScorer::score(self, context, texts) {
            Ok(scores) => scores,
            Err(error) => {
                tracing::warn!(%error, "神经重打分失败，本次不用");
                Vec::new()
            }
        }
    }
}

/// P2C 模型：以按键为条件，新版权重同时使用光标前文。
///
/// 冻结集 8322 句上比字级模型的重排高 0.69 个点（41.80% → 42.49%，配对 McNemar p=0.003），
/// 延迟也低（中位 18.5 对 22.0 ms），而且同一个模型还能造词——所以整句重排换成它。
/// 留出验证过 λ 没有过拟合：0.5 / 0.75 / 1.0 在两半上都赢，只有 0.25 会输。
pub struct P2cScorer(pub CharScorer);

impl P2cScorer {
    /// 字表里没有 `<sep>` 的不是 P2C 模型，建不出来。
    pub fn new(scorer: CharScorer) -> Option<Self> {
        scorer.vocab().sep()?;
        Some(Self(scorer))
    }
}

impl SentenceScorer for P2cScorer {
    fn score(&self, context: &str, keys: &str, texts: &[&str]) -> Vec<f64> {
        if !all_known(&self.0, texts) {
            return Vec::new();
        }
        match self.0.score_p2c_with_context(keys, context, texts) {
            Ok(scores) => scores,
            Err(error) => {
                tracing::warn!(%error, "P2C rescoring failed");
                Vec::new()
            }
        }
    }

    fn generate(&self, keys: &str, beam: usize, max_chars: usize) -> Vec<String> {
        self.generate_with_context("", keys, beam, max_chars)
    }

    fn generate_with_context(
        &self,
        context: &str,
        keys: &str,
        beam: usize,
        max_chars: usize,
    ) -> Vec<String> {
        self.generate_with_mode(context, keys, GenerationMode::Full, beam, max_chars)
    }

    fn generate_with_mode(
        &self,
        context: &str,
        keys: &str,
        mode: GenerationMode,
        beam: usize,
        max_chars: usize,
    ) -> Vec<String> {
        self.generate_scored(context, keys, mode, beam, max_chars)
            .into_iter()
            .map(|(text, _)| text)
            .collect()
    }

    fn generate_scored(
        &self,
        context: &str,
        keys: &str,
        mode: GenerationMode,
        beam: usize,
        max_chars: usize,
    ) -> Vec<(String, f64)> {
        let Some(decoder) = P2c::new(self.0.model(), self.0.vocab()) else {
            return Vec::new();
        };
        match decoder.convert_with_mode_constrained(
            keys,
            context,
            mode,
            beam,
            max_chars,
            self.0.phonetics(),
        ) {
            Ok(items) => items
                .into_iter()
                .map(|item| (item.text, item.score))
                .collect(),
            Err(error) => {
                tracing::warn!(%error, "P2C generation failed");
                Vec::new()
            }
        }
    }

    fn score_with_mode(
        &self,
        context: &str,
        keys: &str,
        mode: GenerationMode,
        texts: &[&str],
    ) -> Vec<f64> {
        if !all_known(&self.0, texts) {
            return Vec::new();
        }
        match self.0.score_p2c_with_mode(keys, context, mode, texts, true) {
            Ok(scores) => scores,
            Err(error) => {
                tracing::warn!(%error, "P2C mode rescoring failed");
                Vec::new()
            }
        }
    }

    fn generates(&self) -> bool {
        true
    }

    fn attach_readings(&mut self, readings: &[(char, Vec<String>)]) {
        self.0.set_phonetics(readings);
    }
}
