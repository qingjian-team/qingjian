//! 加载后的随包语言模型。

use std::sync::Arc;

use qingjian_core::sentence::LanguageModel;

use crate::{BigramModel, TrigramModel};

/// 加载后的语言模型。
pub enum LoadedLanguageModel {
    /// 词级三元语言模型，可同时挂进整句词图（[`LanguageModel`]）与选词重排（`PhraseModel`）。
    Trigram(Arc<TrigramModel>),

    /// 旧版二元语言模型。
    Bigram(Box<BigramModel>),
}

impl LoadedLanguageModel {
    /// 转为整句词图用的 `Box<dyn LanguageModel>`。
    pub fn into_language_model(self) -> Box<dyn LanguageModel> {
        match self {
            Self::Trigram(model) => Box::new(model),
            Self::Bigram(model) => model,
        }
    }
}
