//! 整句转换的原样读法护栏：敲错边改写了每个音节都完整的输入时，原样读法可信就退回原样，
//! 另有一份只用静态语言模型的版本给中英混输比分。

use crate::engine::keys::reads_as_typed;
use crate::sentence::Conversion;
use crate::{Engine, Segmentation, sentence};

impl Engine {
    /// 同 [`Self::convert_sentence_with`]，但敲的每个音节都完整（[`reads_as_typed`]）且敲错边改写过结果时，
    /// 若原样读出的路径本身可信（多音节按 [`Self::credible`]，单音节在主词库 / 语言模型里认识），退回原样读法。
    /// 供中英混输的中文段转换、比分与上屏拆词共用，与 [`Self::plain_sentence`] 保持同一道护栏，
    /// 避免高频个人词把完整拼音静默改写（如 `woai` + `rust` 在高频「我在」下被纠成 `我在rust`）。
    pub(in crate::engine) fn convert_sentence_guarded(
        &self,
        segmentation: &Segmentation,
        typos: bool,
        whole: bool,
    ) -> Option<Conversion> {
        self.guard_as_typed(segmentation, typos, whole, Self::convert_sentence_with)
    }

    /// 同 [`Self::convert_sentence_guarded`]，但只用静态语言模型（不带个人 n-gram、个人词频与知意字分布，不做神经重排），
    /// 供中英混输与纯拼音读法比分：个人高频词会把路径拉到静态模型不认识的短语上，静态分骤降，混输比分就失真。
    pub(in crate::engine) fn convert_sentence_static_guarded(
        &self,
        segmentation: &Segmentation,
        typos: bool,
        whole: bool,
    ) -> Option<Conversion> {
        self.guard_as_typed(
            segmentation,
            typos,
            whole,
            Self::convert_sentence_static_with,
        )
    }

    fn guard_as_typed(
        &self,
        segmentation: &Segmentation,
        typos: bool,
        whole: bool,
        convert: impl Fn(
            &Self,
            &[qingjian_dictionary::SyllablePattern<'_>],
            bool,
            bool,
        ) -> Option<Conversion>,
    ) -> Option<Conversion> {
        let patterns = segmentation.patterns();
        let raw = convert(self, &patterns, typos, whole)?;
        if !typos || !raw.altered() || !reads_as_typed(segmentation) {
            return Some(raw);
        }
        let Some(as_typed) = convert(self, &patterns, false, whole) else {
            return Some(raw);
        };
        let ok = if patterns.len() >= 2 {
            self.credible(&as_typed, Some(&raw))
        } else {
            !as_typed.has_placeholder()
                && as_typed.words.iter().all(|word| {
                    if self.language_model.is_empty() {
                        self.in_primary_dictionary(&word.text, &word.syllables)
                    } else {
                        self.language_model.log_prob(None, &word.text).is_some()
                    }
                })
        };
        Some(if ok { as_typed } else { raw })
    }

    fn convert_sentence_static_with(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
        typos: bool,
        whole: bool,
    ) -> Option<Conversion> {
        let dictionaries = self.all_dictionaries();
        let expanded = self.expand_positions(patterns, typos);
        let tones = self.sentence_tones(patterns);
        let input = sentence::SearchInput::new(
            &dictionaries,
            &*self.language_model,
            sentence::Personal::NONE,
            |_| 0,
            |index, syllable| expanded.cost(index, syllable),
        )
        .with_tones(&tones)
        .with_limits(self.search_limits);
        sentence::convert_paths(
            &input,
            &expanded.positions(),
            whole,
            1,
            &mut self.span_cache.borrow_mut(),
        )
        .into_iter()
        .next()
    }
}
