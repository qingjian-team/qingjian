//! 把知意的选词模型接到 Core 的 [`ChoiceModel`] 上。

use qingjian_core::{CharTable, ChoiceModel, ChoiceProfile};

use super::ChoiceScorer;

/// 整句解码器的束宽。后面还有选词头与语言模型重排，再宽准确度不见涨，只会更慢。
const COMPOSE_BEAM: usize = 4;

impl ChoiceModel for ChoiceScorer {
    fn align(&self, keys: &str, syllables: &[String]) -> Option<Vec<u32>> {
        ChoiceScorer::align(self, keys, syllables)
    }

    fn letter_units(&self, keys: &str) -> Vec<u32> {
        ChoiceScorer::letter_units(self, keys)
    }

    fn score(&self, context: &str, typed: &[u32], texts: &[&str]) -> Vec<f32> {
        match ChoiceScorer::score(self, context, typed, texts) {
            Ok(scores) => scores,
            Err(error) => {
                tracing::warn!(%error, "知意选词打分失败，本次不重排");
                Vec::new()
            }
        }
    }

    fn compose(&self, context: &str, syllables: &[(&str, bool)]) -> Option<CharTable> {
        let profile = self.profile();
        match ChoiceScorer::compose(self, context, syllables) {
            Ok(rows) => {
                rows.map(|rows| CharTable::new(self.char_index(), rows).with_profile(profile))
            }
            Err(error) => {
                tracing::warn!(%error, "zhiyi char table compose failed");
                None
            }
        }
    }

    fn has_sentence_composer(&self) -> bool {
        ChoiceScorer::has_sentence_decoder(self)
    }

    fn compose_sentences(
        &self,
        context: &str,
        syllables: &[(&str, bool)],
        k: usize,
    ) -> Vec<String> {
        match ChoiceScorer::compose_sentences(self, context, syllables, k, COMPOSE_BEAM) {
            Ok(items) => items.into_iter().map(|(text, _)| text).collect(),
            Err(error) => {
                tracing::warn!(%error, "zhiyi decoder sentence compose failed");
                Vec::new()
            }
        }
    }

    fn profile(&self) -> ChoiceProfile {
        ChoiceScorer::profile(self)
    }
}
