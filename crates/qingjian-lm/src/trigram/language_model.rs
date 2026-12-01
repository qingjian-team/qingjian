//! 把三元模型当整句词图的语言模型（[`LanguageModel`]）：逐词问 ln P，词表里没有的词交回 Core 兜底；
//! 词表含 `<s>` 时句首自动走句首二元 / 三元转移，并提供二元后继联想。

use qingjian_core::sentence::LanguageModel;

use super::TrigramModel;

impl LanguageModel for TrigramModel {
    fn successors(&self, previous: &str, limit: usize) -> Vec<String> {
        self.successors_of(previous, limit)
    }

    fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
        let word = self.word(word)?;
        let log10 = match previous {
            None => self.bos_unigram_log10(word),
            Some(p) => self.log10(None, self.word(p), word),
        };
        Some(log10 * std::f64::consts::LN_10)
    }

    fn log_prob_trigram(
        &self,
        earlier: Option<&str>,
        previous: Option<&str>,
        word: &str,
    ) -> Option<f64> {
        let word = self.word(word)?;
        let log10 = match previous {
            None => self.bos_unigram_log10(word),
            Some(p) => match self.word(p) {
                Some(prev_id) => match earlier {
                    None => self.bos_bigram_log10(prev_id, word),
                    Some(e) => self.log10(self.word(e), Some(prev_id), word),
                },
                // 前词不在词表时当作没有前文，前前词也一并不用
                None => self.log10(None, None, word),
            },
        };
        Some(log10 * std::f64::consts::LN_10)
    }
}
