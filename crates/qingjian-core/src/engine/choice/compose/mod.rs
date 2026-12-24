//! 让选词模型按音节出整句：不带解码器的模型给词图一张字分布表，带解码器的直接给整句。
//! 都在后台算，按「前文 + 音节」缓存；没算过就记下来等壳送去后台，这次先不用。

mod request;

use std::sync::Arc;

use qingjian_dictionary::SyllablePattern;

use super::{CharTable, ChoiceRanker, take_last_chars};
use crate::engine::Engine;

pub(crate) use request::ComposeRequest;

/// 解码器接的音节数：一个音节用不着整句，再长的一句超出解码器的位置数。
const DECODER_SYLLABLES: std::ops::RangeInclusive<usize> = 2..=24;

impl Engine {
    /// 这段音节的字分布，整句词图给路径上的字打分用。带解码器的模型不出字分布，
    /// 整句由 [`Self::composed_sentences`] 在胜出的切分上只要一次，打平的几种切分不各跑一遍解码器。
    pub(in crate::engine) fn char_table(
        &self,
        patterns: &[SyllablePattern<'_>],
    ) -> Option<Arc<CharTable>> {
        let choice = self.choice.as_ref()?;
        if choice.model.has_sentence_composer() {
            return None;
        }
        self.composed(choice, patterns, ChoiceRanker::table)?
    }

    /// 解码器按这段音节生成的整句，最好的在前；还没算好、模型不带解码器时返回 `None`。
    pub(in crate::engine) fn composed_sentences(
        &self,
        patterns: &[SyllablePattern<'_>],
    ) -> Option<Vec<String>> {
        let choice = self.choice.as_ref()?;
        if !choice.model.has_sentence_composer() || !DECODER_SYLLABLES.contains(&patterns.len()) {
            return None;
        }
        self.composed(choice, patterns, ChoiceRanker::composed_sentences)
    }

    /// 按这段输入查缓存，没有就记下请求，等壳停顿后和选词打分一起送去后台（[`Self::request_choice`]）。
    fn composed<T>(
        &self,
        choice: &ChoiceRanker,
        patterns: &[SyllablePattern<'_>],
        cached: impl Fn(&ChoiceRanker, &str) -> Option<T>,
    ) -> Option<T> {
        let limit = self
            .choice_tier
            .context_chars_capped(false, choice.model.profile().max_context_chars);
        let context = match &self.rescoring_before {
            Some(before) => take_last_chars(before, limit),
            None => self.history.recent(limit).to_owned(),
        };
        let key = compose_key(&context, patterns);
        if let Some(found) = cached(choice, &key) {
            return Some(found);
        }
        let mut wanted = choice.compose_wanted.borrow_mut();
        if !wanted.iter().any(|request| request.key == key) {
            wanted.push(ComposeRequest {
                key,
                context,
                syllables: patterns
                    .iter()
                    .map(|p| (p.text.to_owned(), p.complete))
                    .collect(),
            });
        }
        None
    }

    /// 查询开头：上一次查询记下、还没送出的出字请求作废，只留这次要的。逐键打字时每个前缀都会记一条，
    /// 不清的话停键后几十个过时前缀排队先算，整句那张表要等好几百毫秒（空格早就上屏了）。
    pub(in crate::engine) fn forget_stale_compose(&self) {
        if let Some(choice) = &self.choice {
            choice.compose_wanted.borrow_mut().clear();
        }
    }
}

/// 字分布的缓存键：前文与音节串（敲全的音节后跟 `|`，没敲全的跟 `~`）。
fn compose_key(context: &str, patterns: &[SyllablePattern<'_>]) -> String {
    let mut key = String::with_capacity(context.len() + 8 * patterns.len());
    key.push_str(context);
    key.push('\x01');
    for pattern in patterns {
        key.push_str(pattern.text);
        key.push(if pattern.complete { '|' } else { '~' });
    }
    key
}
