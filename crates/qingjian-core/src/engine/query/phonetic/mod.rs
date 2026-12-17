//! 拼音侧的候选生成：切分、拼写纠错、词级查找与排序；整句、英文、快捷与 emoji 这些附加候选见 [`extras`]。

mod extras;
mod lookup;
mod parse;
mod rank;
mod stream;

use std::time::Instant;

use crate::engine::decoded::EngineDecoded;
use crate::engine::query::phonetic::parse::ParseOutcome;
use crate::{Engine, ParseError, Query, Segmentation};

/// 排序用的选择次数里，真在这串键下选过的一次顶这么多次全拼按简拼记的（见 [`crate::engine::ABBREVIATION_CHOICE_PREFIX`]）。
pub(super) const CHOICE_TIERS: u32 = 1024;

/// 第 `index` 条切分的前 `syllables` 个音节吃掉多少覆盖量（混输按键，非混输按字母）。
/// `keys_for` 收的是全拼串的字节偏移，音节之间有 `'`，所以字母数要加上分隔符数量。
pub(super) fn phonetic_span(
    segmentations: &[Segmentation],
    sources: &[usize],
    readings: &[EngineDecoded],
    mixed_readings: bool,
    index: usize,
    syllables: usize,
) -> usize {
    let segmentation = &segmentations[index];
    let letters: usize = segmentation
        .syllables
        .iter()
        .take(syllables)
        .map(|syllable| syllable.text.len())
        .sum();
    match sources
        .get(index)
        .and_then(|source| readings.get(*source))
        .filter(|_| mixed_readings)
    {
        Some(reading) => reading.keys_for(letters + syllables.saturating_sub(1)),
        None => letters,
    }
}

impl Engine {
    /// 拼音侧（全拼 / 双拼 / 注音）的候选生成：整段作用域是一串读音。
    /// 双拼直接辅码生效且按键数 ≥ 3 时先走字节偏移音节-辅码 DAG，最优路径未用到辅码边时回落到标准管线。
    pub(super) fn query_phonetic(
        &self,
        keys: &str,
        rest: String,
        start: Instant,
    ) -> Result<Query, ParseError> {
        if self.should_use_direct_aux(keys) {
            return self.query_direct_aux(keys, rest, start);
        }
        self.query_phonetic_standard(keys, rest, start)
    }

    pub(super) fn query_phonetic_standard(
        &self,
        keys: &str,
        rest: String,
        start: Instant,
    ) -> Result<Query, ParseError> {
        let parsed = match self.parse_phonetic(keys, &rest, start)? {
            ParseOutcome::Early(query) => return Ok(query),
            ParseOutcome::Ready(parsed) => parsed,
        };
        let aux_code = self.aux_filter();
        let lookup_out = self.lookup_phonetic(&parsed, keys, aux_code);
        Ok(self.rank_and_finish_phonetic(parsed, lookup_out, keys, rest, aux_code))
    }
}
