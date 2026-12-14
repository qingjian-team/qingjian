//! 联合排序用的同口径 P2C 分：按整句生成的同一组条件（前文、整段按键、输入模式）给没进束的词图整句补的分。
//!
//! 与 [`super::NeuralCache`] 的重打分表分开存：那边是 `score` 的口径（只看前文与按键），
//! 这里带输入模式与 `<eos>` 终止概率，和束搜索给生成整句的分可以直接比。

use std::collections::HashMap;

use crate::sentence::GenerationMode;

/// 送去后台补分的一批文本，连同它们的条件：`(前文, 整段按键, 输入模式, 文本)`。
pub(crate) type ModeRequest = (String, String, GenerationMode, Vec<String>);

/// 一组条件下各文本的同口径 P2C 分，外加还没分、等着送去后台的文本。
#[derive(Debug, Default)]
pub(crate) struct ModeScores {
    /// 这些分对应的前文、整段按键与输入模式；任一变了整张作废。
    condition: Option<(String, String, GenerationMode)>,

    scores: HashMap<String, f64>,

    /// 还没分、等着随下一次后台任务送去的文本（不重复）。
    wanted: Vec<String>,
}

impl ModeScores {
    /// 换条件：前文、按键、模式任一变了就整张清掉。
    pub fn ensure_condition(&mut self, context: &str, keys: &str, mode: GenerationMode) {
        let same = self
            .condition
            .as_ref()
            .is_some_and(|(c, k, m)| c == context && k == keys && *m == mode);
        if !same {
            self.condition = Some((context.to_owned(), keys.to_owned(), mode));
            self.scores.clear();
            self.wanted.clear();
        }
    }

    pub fn get(&self, text: &str) -> Option<f64> {
        self.scores.get(text).copied()
    }

    pub fn insert(&mut self, text: &str, score: f64) {
        self.scores.insert(text.to_owned(), score);
    }

    /// 记下一条要补分的文本；已经有分或已经在等的不重复记。
    pub fn want(&mut self, text: &str) {
        if !self.scores.contains_key(text) && !self.wanted.iter().any(|w| w == text) {
            self.wanted.push(text.to_owned());
        }
    }

    pub fn has_wanted(&self) -> bool {
        !self.wanted.is_empty()
    }

    /// 取走等着送去后台的文本，连同它们的条件。
    pub fn take_wanted(&mut self) -> Option<ModeRequest> {
        if self.wanted.is_empty() {
            return None;
        }
        let (context, keys, mode) = self.condition.clone()?;
        Some((context, keys, mode, std::mem::take(&mut self.wanted)))
    }

    /// 收后台补好的分；条件已经变了的丢掉。
    pub fn insert_scored(&mut self, request: &ModeRequest, scores: &[f64]) {
        let (context, keys, mode, texts) = request;
        let current = self
            .condition
            .as_ref()
            .is_some_and(|(c, k, m)| c == context && k == keys && m == mode);
        if !current || texts.len() != scores.len() {
            return;
        }
        for (text, &score) in texts.iter().zip(scores) {
            self.wanted.retain(|w| w != text);
            self.scores.insert(text.clone(), score);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ModeScores;
    use crate::sentence::GenerationMode;

    #[test]
    fn scores_for_an_old_condition_are_dropped() {
        let mut scores = ModeScores::default();
        scores.ensure_condition("前文", "nihao", GenerationMode::Full);
        scores.want("你好");
        let request = scores.take_wanted().expect("wanted");
        scores.ensure_condition("前文", "nihaoa", GenerationMode::Full);
        scores.insert_scored(&request, &[-1.0]);
        assert_eq!(scores.get("你好"), None);
    }

    #[test]
    fn wanted_texts_are_sent_with_their_condition() {
        let mut scores = ModeScores::default();
        scores.ensure_condition("前文", "nihao", GenerationMode::Partial);
        scores.want("你好");
        scores.want("你好");
        let request = scores.take_wanted().expect("wanted");
        assert_eq!(
            request,
            (
                "前文".to_owned(),
                "nihao".to_owned(),
                GenerationMode::Partial,
                vec!["你好".to_owned()]
            )
        );
        scores.insert_scored(&request, &[-2.5]);
        assert_eq!(scores.get("你好"), Some(-2.5));
        assert!(!scores.has_wanted());
    }
}
