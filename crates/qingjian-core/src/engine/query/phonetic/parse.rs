//! 拼音查词第一阶段：读法解码、句首/句末英文拆分、音节切分、拼写纠错与混输主切分挑选。

use std::time::{Duration, Instant};

use crate::correction::Correction;
use crate::engine::decoded::{EngineDecoded, raw_keys};
use crate::engine::query::EnglishTail;
use crate::engine::query::english_mix::MixedTailVerdict;
use crate::engine::query::phonetic::phonetic_span;
use crate::engine::query::shuangpin_abbr::shuangpin_abbr_reading_penalty;
use crate::{CandidateList, Engine, ParseError, Query, Segmentation, Timings, correction};

pub(super) enum ParseOutcome {
    Ready(ParsedPhonetic),
    Early(Query),
}

pub(super) struct ParsedPhonetic {
    pub readings: Vec<EngineDecoded>,
    pub english_tail: Option<EnglishTail>,
    pub head_wins: bool,
    pub shuangpin_head_decoded: Option<EngineDecoded>,
    pub segmentations: Vec<Segmentation>,
    /// 拼写纠错生效前原本完整覆盖输入的切分（供错音表按原读音查词，避免被拼写纠错吞掉）。
    pub raw_segmentations: Vec<Segmentation>,
    pub raw_tail_empty: bool,
    pub tail: String,
    pub sources: Vec<usize>,
    pub inner_unlikely: bool,
    pub trailing_single: bool,
    pub unlikely: bool,
    pub correction: Option<Correction>,
    pub mixed_readings: bool,
    pub tones: Vec<Option<u8>>,
    pub parse: Duration,
}

impl ParsedPhonetic {
    pub(super) fn decoded(&self) -> Option<&EngineDecoded> {
        self.readings.first()
    }

    pub(super) fn scope<'a>(&'a self, keys: &'a str) -> &'a str {
        self.decoded().map_or(keys, EngineDecoded::pinyin)
    }

    pub(super) fn span(&self, index: usize, syllables: usize) -> usize {
        phonetic_span(
            &self.segmentations,
            &self.sources,
            &self.readings,
            self.mixed_readings,
            index,
            syllables,
        )
    }
}

impl Engine {
    pub(super) fn parse_phonetic(
        &self,
        keys: &str,
        rest: &str,
        start: Instant,
    ) -> Result<ParseOutcome, ParseError> {
        // 双拼先解成全拼（音节间已用 `'` 连好，切分没有歧义），之后与全拼同路；解不动的键当尾巴。
        // 开了混输时一段键有多条读法，主读法管显示与尾巴，其余读法只多给切分
        let readings = self.decode_readings(keys);
        let decoded = readings.first();
        let scope: &str = decoded.map_or(keys, EngineDecoded::pinyin);
        // 末尾是英文词（`woxiangxuehaorust` / 双拼 `woderust`）：拼音候选与整句只按头段算，尾段整个跟在整句后面。
        // 整段也能读成拼音时（`database`、`…rust` 当简拼）两种读法比分，英文赢了才按头段算，
        // 输了整段按拼音读、英文读法排在拼音整句后面
        let mut english_tail = if !self.zhuyin {
            self.split_english_tail(keys)
        } else {
            None
        };
        let head_wins = match english_tail.as_mut() {
            Some(tail) if !tail.competes => true,
            Some(tail) => match self.compare_mixed_tail(keys, tail) {
                MixedTailVerdict::Wins => true,
                MixedTailVerdict::CloseLoss => false,
                MixedTailVerdict::ClearLoss => {
                    tail.personal_fallback = false;
                    false
                }
            },
            None => false,
        };
        // 开头是英文词、后接完整拼音（`firefoxliulanqi` → Firefox浏览器、`githubvhhc` → GitHub账号）：
        // 句末英文未胜出且不在辅码筛词态时尝试，胜出则走独立分支，避免把尾段拼音词裸放到头段导致上屏消费错位
        if !head_wins
            && !self.zhuyin
            && self.aux_filter().is_none()
            && let Some(english_head) = self.split_english_head(keys)
            && (!english_head.competes || self.mixed_head_beats_plain(keys, &english_head))
            && let Some(query) = self.query_english_head(keys, &english_head, rest, start)
        {
            return Ok(ParseOutcome::Early(query));
        }
        let shuangpin_head_decoded = (head_wins && self.shuangpin.is_some())
            .then(|| {
                english_tail
                    .as_ref()
                    .and_then(|t| self.best_decoded(&keys[..t.head_len]))
            })
            .flatten();
        let parsed = match (decoded, &english_tail) {
            (Some(_), Some(tail)) if head_wins => self
                .segment_for_english_tail(&keys[..tail.head_len])
                .map(|s| (s, "", vec![]))
                .ok_or(ParseError::NoSegmentation),
            (Some(_), _) => {
                // 混输：每条读法各给一条切分（解不动的尾巴留在主读法上）
                let mut segs: Vec<Segmentation> = Vec::new();
                let mut sources: Vec<usize> = Vec::new();
                for (index, reading) in readings.iter().enumerate() {
                    if let Some(seg) = reading.segmentation()
                        && !segs
                            .iter()
                            .any(|existing| existing.syllables == seg.syllables)
                    {
                        segs.push(seg);
                        sources.push(index);
                    }
                }
                if segs.is_empty() {
                    Err(ParseError::NoSegmentation)
                } else {
                    // 尾巴：有一条读法把整段解完就没有解不动的键；都解不完时取第一条解出切分的读法
                    //（双拼方案下打全拼 `beijing`，主读法解不动、全拼读法解完）
                    let complete = sources.iter().any(|index| {
                        readings
                            .get(*index)
                            .is_some_and(|reading| reading.tail().is_empty())
                    });
                    let tail = if complete {
                        ""
                    } else {
                        sources
                            .first()
                            .and_then(|index| readings.get(*index))
                            .map_or("", EngineDecoded::tail)
                    };
                    Ok((segs, tail, sources))
                }
            }
            (None, Some(tail)) if head_wins => self
                .segment(&keys[..tail.head_len])
                .map(|s| (s, "", vec![])),
            _ => self.segment_longest_prefix(keys).map(|(s, tail)| {
                let sources = vec![0; s.len()];
                (s, tail, sources)
            }),
        };
        // 连第一个字母都切不动（`impor`）：双拼若首音节就敲错（如小鹤 `nohc` → `nihc`）先试纠错，
        // 仍救不回来再只出英文词 / 补全、快捷候选
        let early_correction = if parsed.is_err() && self.shuangpin.is_some() && !head_wins {
            self.active_correction(keys)
        } else {
            None
        };
        let (segmentations, tail, sources) = match parsed {
            Ok(parsed) => parsed,
            Err(_) if early_correction.is_some() => (
                vec![early_correction.as_ref().unwrap().segmentation.clone()],
                "",
                vec![0],
            ),
            Err(error) => {
                let mut items = Vec::new();
                self.insert_english(&mut items, true, false, false);
                self.insert_shortcuts(&mut items, keys);
                // 整段拼不成拼音、只剩英文词的回落路径也要配符号：`iota` / `upsilon`
                // 拼不成拼音，但英文词表里有，同样的希腊字母名不能只有它们没符号。
                self.insert_emoji(&mut items);
                if items.is_empty() {
                    return Err(error);
                }
                let raw_display =
                    self.shuangpin_raw_display(items.first(), || raw_keys(decoded, keys));
                return Ok(ParseOutcome::Early(Query {
                    segmentations: Vec::new(),
                    spelled: 0,
                    candidates: CandidateList { items },
                    tail: keys.to_owned(),
                    text: self.composition.text().to_owned(),
                    cursor: self.composition.cursor(),
                    rest: rest.to_owned(),
                    decoded_keys: self.shuangpin.is_some() || self.zhuyin,
                    shuangpin_raw_preedit: self.shuangpin.is_some() && self.shuangpin_raw_preedit,
                    shuangpin_raw_window: self.shuangpin.is_some() && self.shuangpin_raw_window,
                    raw_display,
                    typed_display: decoded.as_ref().map(|d| d.marked()),
                    typed_case: None,
                    pinyin_choices: Vec::new(),
                    correction: None,
                    aux: None,
                    syllable_aux: Vec::new(),
                    held: String::new(),
                    timings: Timings {
                        parse: start.elapsed(),
                        lookup: Duration::ZERO,
                        rank: Duration::ZERO,
                    },
                }));
            }
        };
        // 拼音「不像话」时试拼写纠错；纠正生效则按纠正后的切分查词，原串只用来记学习与显示。
        // 混输时按最完整且盖满整段输入（`tail` 为空）的那条切分判断，别被双拼读法留下的半截音节带偏
        // （`women` 双拼读成 wo'me'n… 会让英文词 women 排到 我们 前面），也别把断尾半截读法（`kdaf` 的 `kai`）当整段完整
        let reading_covers_all = |index: usize| {
            sources
                .get(index)
                .and_then(|source| readings.get(*source))
                .is_none_or(|reading| reading.tail().is_empty())
        };
        let judged = segmentations
            .iter()
            .enumerate()
            .find(|(index, segmentation)| {
                reading_covers_all(*index) && segmentation.syllables.iter().all(|x| x.complete)
            })
            .or_else(|| {
                segmentations
                    .iter()
                    .enumerate()
                    .find(|(index, _)| reading_covers_all(*index))
            })
            .map(|(_, segmentation)| segmentation)
            .or_else(|| segmentations.first());
        let inner_unlikely = correction::unlikely_pinyin(judged, tail);
        let trailing_single = correction::trailing_single_letter(judged);
        let unlikely = inner_unlikely || trailing_single;
        let correction = if early_correction.is_some() {
            early_correction
        } else if (unlikely || self.composition.has_touch_hints()) && !head_wins {
            let target = if self.shuangpin.is_some() {
                keys
            } else {
                scope
            };
            self.active_correction(target)
        } else {
            None
        };
        let raw_tail_empty = tail.is_empty();
        let (raw_segmentations, mut segmentations, tail, mut sources): (
            Vec<Segmentation>,
            Vec<Segmentation>,
            String,
            Vec<usize>,
        ) = match &correction {
            Some(c) => (
                if raw_tail_empty {
                    segmentations
                } else {
                    Vec::new()
                },
                vec![c.segmentation.clone()],
                String::new(),
                vec![0],
            ),
            None => (Vec::new(), segmentations, tail.to_owned(), sources),
        };
        // 混输时同一段键有多条读法，切分的全拼长度在不同读法之间不可比（双拼展开与全拼不一定同长），
        // 覆盖量一律换算成敲了多少键来比；非混输（以及英文尾胜出或纠错生效时）仍是字母数
        let mixed_readings =
            readings.len() > 1 && correction.is_none() && !(english_tail.is_some() && head_wins);
        // 混输：主切分先看谁盖住的键多（只解出开头一个音节的读法不能当主切分，否则
        // `doubudui` 会由 `duo` 那半条读法当家、出 多 / 躲 / 朵），键数相同再比整句分数
        if mixed_readings && segmentations.len() > 1 {
            let has_complete_reading = readings.iter().any(EngineDecoded::is_complete);
            let mut best = 0;
            let mut best_keys = 0;
            let mut best_score = f64::NEG_INFINITY;
            for index in 0..segmentations.len() {
                let covered = phonetic_span(
                    &segmentations,
                    &sources,
                    &readings,
                    mixed_readings,
                    index,
                    segmentations[index].syllables.len(),
                );
                let penalty = if self.shuangpin.is_some() {
                    shuangpin_abbr_reading_penalty(&segmentations[index], has_complete_reading)
                } else {
                    0.0
                };
                let score = self
                    .convert_sentence_with(
                        &segmentations[index].patterns(),
                        correction.is_none() && self.shuangpin.is_none(),
                        true,
                    )
                    .filter(|conversion| !conversion.has_placeholder())
                    .map_or(f64::NEG_INFINITY, |conversion| conversion.score - penalty);
                if covered > best_keys || (covered == best_keys && score > best_score) {
                    best = index;
                    best_keys = covered;
                    best_score = score;
                }
            }
            segmentations.swap(0, best);
            // 切分与它来自哪条读法是一对，一起换，否则按索引取读法会错位（覆盖率换算错）
            sources.swap(0, best);
        }
        let parse = start.elapsed();
        // 注音每个音节敲的声调：词库不带调，查词照旧，只在排序里把对不上的字词往后放。纠错换了切分时不比
        let tones = match (readings.first(), &correction) {
            (Some(d), None) => d.tones(),
            _ => Vec::new(),
        };
        Ok(ParseOutcome::Ready(ParsedPhonetic {
            readings,
            english_tail,
            head_wins,
            shuangpin_head_decoded,
            segmentations,
            raw_segmentations,
            raw_tail_empty,
            tail,
            sources,
            inner_unlikely,
            trailing_single,
            unlikely,
            correction,
            mixed_readings,
            tones,
            parse,
        }))
    }
}
