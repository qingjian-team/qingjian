/// 整句转换的打分来源：词级语言模型。实现放兄弟 crate（`qingjian-lm`），Core 只认这个 trait。
pub trait LanguageModel: Send {
    /// `log P(word | previous)`；`previous` 为 `None` 表示句首。模型不认识 `word` 时返回 `None`，
    /// 由 Core 用词库词频兜底。
    fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64>;

    /// `log P(word | earlier previous)`：三元模型覆盖它，缺省退回 [`Self::log_prob`]。
    fn log_prob_trigram(
        &self,
        _earlier: Option<&str>,
        previous: Option<&str>,
        word: &str,
    ) -> Option<f64> {
        self.log_prob(previous, word)
    }

    /// 可选：把词映射为模型内部编号，供词图节点缓存，省去每个前驱上的重复词表二分。
    /// 返回 `None` 表示不支持按编号查；`Some(None)` 表示词不在词表；`Some(Some(id))` 为词编号。
    fn lookup_word_id(&self, _word: &str) -> Option<Option<u32>> {
        None
    }

    /// 可选：为存活前驱 `(earlier, previous)` 预解析二元历史编号（`at_sentence_second` 表示前词是句首第 1 词）。
    fn trigram_history(
        &self,
        _earlier: Option<u32>,
        _previous: u32,
        _at_sentence_second: bool,
    ) -> Option<u32> {
        None
    }

    /// 按已解析的词编号与二元历史编号查三元 `log P(word | earlier, previous)`；
    /// 仅在 [`Self::lookup_word_id`] 返回 `Some` 时由词图调用。
    fn log_prob_trigram_by_id(
        &self,
        _has_previous: bool,
        _at_sentence_second: bool,
        _previous: Option<u32>,
        _history: Option<u32>,
        _word: Option<u32>,
    ) -> Option<f64> {
        None
    }

    /// 最常跟在 `previous` 后面的词与 `ln P(词 | previous)`，最多 `limit` 个、最常见的在前（上屏后的联想用）；模型列不出来时为空。
    fn successors(&self, _previous: &str, _limit: usize) -> Vec<(String, f64)> {
        Vec::new()
    }

    /// 没接模型（什么词都不认识），「模型认不认识这个词」就没有意义。
    fn is_empty(&self) -> bool {
        false
    }
}

/// 没接语言模型：一律兜底，整句转换退化为一元词频。
#[derive(Debug, Default, Clone, Copy)]
pub struct NoLanguageModel;

impl LanguageModel for NoLanguageModel {
    fn log_prob(&self, _previous: Option<&str>, _word: &str) -> Option<f64> {
        None
    }

    fn is_empty(&self) -> bool {
        true
    }
}

/// 同一份三元模型可同时交给整句词图（`LanguageModel`）和选词重排（`PhraseModel`），只映射一次文件。
impl<T: LanguageModel + Sync + ?Sized> LanguageModel for std::sync::Arc<T> {
    fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
        (**self).log_prob(previous, word)
    }

    fn log_prob_trigram(
        &self,
        earlier: Option<&str>,
        previous: Option<&str>,
        word: &str,
    ) -> Option<f64> {
        (**self).log_prob_trigram(earlier, previous, word)
    }

    fn lookup_word_id(&self, word: &str) -> Option<Option<u32>> {
        (**self).lookup_word_id(word)
    }

    fn trigram_history(
        &self,
        earlier: Option<u32>,
        previous: u32,
        at_sentence_second: bool,
    ) -> Option<u32> {
        (**self).trigram_history(earlier, previous, at_sentence_second)
    }

    fn log_prob_trigram_by_id(
        &self,
        has_previous: bool,
        at_sentence_second: bool,
        previous: Option<u32>,
        history: Option<u32>,
        word: Option<u32>,
    ) -> Option<f64> {
        (**self).log_prob_trigram_by_id(has_previous, at_sentence_second, previous, history, word)
    }

    fn successors(&self, previous: &str, limit: usize) -> Vec<(String, f64)> {
        (**self).successors(previous, limit)
    }

    fn is_empty(&self) -> bool {
        (**self).is_empty()
    }
}
