//! 拼音查词第二阶段：逐切分流式查词、前缀枚举与流式有界预选。

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use qingjian_dictionary::{Match, canonical_syllable};

use crate::engine::keys::{abbreviated_count, choice_key, pattern_key};
use crate::engine::query::lookup::CANDIDATE_LOOKUP_CAP;
use crate::engine::query::phonetic::parse::ParsedPhonetic;
use crate::engine::query::phonetic::stream::{STREAM_COMPACT_AT, compact_stream_scored};
use crate::engine::{ABBREVIATION_CHOICE_PREFIX, Learner, MAX_CANDIDATES};
use crate::ranking::{FUZZY_PENALTY, Scored};
use crate::{Engine, parser};

pub(super) struct LookupOutput<'a> {
    pub scored: Vec<Scored<'a>>,
    pub user_words: HashSet<(&'a str, &'a str)>,
    pub mixed_choices: HashMap<(&'a str, &'a str), u32>,
    pub mixed_abbr_choices: HashMap<(&'a str, &'a str), u32>,
    pub whole: usize,
    pub first: usize,
    pub clean: bool,
    pub shuangpin_corrected: bool,
    pub letters: String,
    pub abbreviation_keys: Vec<String>,
    pub literal_has_choice: Vec<bool>,
    pub abbr_has_choice: Vec<bool>,
    pub stream_has_choice: bool,
    pub lookup: Duration,
}

impl Engine {
    pub(super) fn lookup_phonetic<'a>(
        &'a self,
        parsed: &ParsedPhonetic,
        keys: &str,
        aux_code: Option<&str>,
    ) -> LookupOutput<'a> {
        let start = Instant::now();
        let decoded = parsed.decoded();
        let scope = parsed.scope(keys);
        // 覆盖量的单位与 coverage 一致：混输按键算，非混输按字母算
        let whole = (0..parsed.segmentations.len())
            .map(|index| parsed.span(index, parsed.segmentations[index].syllables.len()))
            .max()
            .unwrap_or(0);
        let first = parsed
            .segmentations
            .first()
            .map_or(0, |_| parsed.span(0, 1));
        let shuangpin_corrected = self.shuangpin.is_some() && parsed.correction.is_some();
        let letters = if shuangpin_corrected {
            parsed
                .correction
                .as_ref()
                .map_or_else(String::new, |c| c.segmentation.joined(""))
        } else if let Some(head_decoded) = &parsed.shuangpin_head_decoded {
            choice_key(head_decoded.pinyin(), head_decoded.pinyin().len())
        } else if parsed.mixed_readings {
            choice_key(keys, keys.len())
        } else {
            choice_key(scope, scope.len())
        };
        let abbreviation_keys: Vec<String> = (0..=letters.len())
            .map(|end| format!("{ABBREVIATION_CHOICE_PREFIX}{}", &letters[..end]))
            .collect();
        let literal_has_choice: Vec<bool> = (0..=letters.len())
            .map(|end| self.learner.has_choices_for(&letters[..end]))
            .collect();
        let abbr_has_choice: Vec<bool> = abbreviation_keys
            .iter()
            .map(|key| self.learner.has_choices_for(key))
            .collect();
        let stream_has_choice =
            literal_has_choice.iter().any(|&b| b) || abbr_has_choice.iter().any(|&b| b);

        let mut scored = Vec::new();
        // 不同切分共享很多前缀（`zh g d o…` 的各种切法前几段一样）：
        // - 非混输时直接记录已发射过的 `(前缀模式, 覆盖量, 简拼数, 拆分态)` 并流式 `visit_exact_all`，
        //   既跳过跨切分的重复推送（避免首音节单字被重复塞进受保护区几十倍），又零 `Vec<Match>` 缓存堆开销；
        // - 混输时才用 `memo` 缓存前缀命中，避免重复查词。
        let mut memo: HashMap<String, Vec<Match<'a>>> = HashMap::new();
        let mut emitted_prefixes: HashSet<(String, usize, usize, bool)> = HashSet::new();
        let mut compact_scratch: Vec<(crate::ranking::PreselectKey, Scored<'a>)> = Vec::new();
        let mut next_compact_at = STREAM_COMPACT_AT;
        // 有一种切法全是完整音节时，别的切法里拆开的音节（`shan` 拆成 `s h an` / `sha n`）多半不是用户的意思
        let clean = parsed
            .segmentations
            .iter()
            .any(|s| s.syllables.iter().all(|x| x.complete));
        // 至少有一种切法前面的音节全是完整的（仅末音节可能还没打完，如 `gong f…`、`kai f…`、`dao shi h…`）：
        // 这种输入下，别条切法把前面完整音节拆碎产生的不完整前缀（`g…` 个/给、`g… o` 乖哦、`d…` 的）
        // 同样属于拆开音节的读法，不应伪装成正常前缀或借单字母学习记录抢占首页
        let has_unsplit_prefix = parsed.segmentations.iter().any(|s| {
            s.syllables[..s.syllables.len().saturating_sub(1)]
                .iter()
                .all(|x| x.complete)
        });
        let shuangpin_has_complete = self.shuangpin.is_some()
            && parsed
                .readings
                .iter()
                .any(crate::engine::decoded::EngineDecoded::is_complete);
        // 盖住整段、不靠拆开音节读出的用户词（自造词、接受过的云端词）：(词, 拼音)
        let mut user_words: HashSet<(&'a str, &'a str)> = HashSet::new();
        // 混输（双拼同时接受全拼）时 `coverage` 按原始键数算，不同读法对应不同长度的全拼前缀；
        // 上屏记的是解码全拼，这里按每条读法的全拼前缀查好选择权重，避免拿双拼原键去查全拼记录而查不到。
        let mut mixed_choices: HashMap<(&'a str, &'a str), u32> = HashMap::new();
        let mut mixed_abbr_choices: HashMap<(&'a str, &'a str), u32> = HashMap::new();
        // 精确命中（整词/单字）按排序键第一档永远排在更长词前面。攒够一页候选的条数后，
        // 后面的切分就不必再为更长词做有界取词（它们进不了前 500 条），省下大词库的前缀扫描。
        let mut first_tier_exact = 0usize;
        let allow_stream_compact = !parsed.mixed_readings && aux_code.is_none();

        for (index, segmentation) in parsed.segmentations.iter().enumerate() {
            let reading = parsed
                .sources
                .get(index)
                .and_then(|source| parsed.readings.get(*source))
                .filter(|_| parsed.mixed_readings);
            let covered_keys = |syllables: usize, letters: usize| match reading {
                Some(reading) => reading.keys_for(letters + syllables.saturating_sub(1)),
                None => letters,
            };
            // 混输：主切分之外的读法只留盖住整段的，解不完的（`doubudui` 的 duo 半条读法）整条跳过
            if parsed.mixed_readings
                && index != 0
                && reading.is_some_and(|reading| !reading.tail().is_empty())
            {
                continue;
            }
            let mut patterns = segmentation.patterns();
            let count = patterns.len();
            let last = &segmentation.syllables[count - 1];
            // 最后一个音节即使打完了也可能还没打完（`xia` 可能是 `xiang` 的前缀），按前缀查；双拼两键就是定局
            if last.complete && decoded.is_none() && parser::is_syllable_prefix(&last.text) {
                patterns[count - 1].complete = false;
            }
            // 词级候选只按敲的原样与模糊音查，敲错变体只进整句词图（它的候选从那边插进来）：
            // 词级排序把音节数对得上的排最前，敲错命中的词（`kaif` → 咖啡）会把更长的原样词挤到后面；
            // 只有单音节带落点提示时补上邻键那个音节。
            let mut expanded = self.fuzzy.expand(&patterns);
            let spatial_last = if count == 1
                && last.complete
                && decoded.is_none()
                && self.spelling_correction
                && self.composition.has_touch_hints()
            {
                self.append_spatial_single_syllable(&mut expanded, &last.text)
            } else {
                Vec::new()
            };
            let positions = expanded.positions();
            // 纯简拼切分（所有音节均不完整，如 `d… sh…` 与 `d… s… h…`、`sh…` 与 `s… h…`）之间
            // 没有拆开任何完整音节，不按音节数分档，交由上下文分与词频公平排序；
            // 双拼多读法下无完整双拼读法（或均为含简拼读法）时，混拼与纯简拼也不按硬分档死压，
            // 统一交由 `word_log_prob - shuangpin_abbr_penalty` 公平竞争（如 `wwum` 为什么 > 我为什么、`jsj` 计算机 > 窘境）
            let pure_abbreviated = patterns.iter().all(|p| !p.complete);
            let shuangpin_abbr_fair = self.shuangpin.is_some()
                && !shuangpin_has_complete
                && patterns.iter().any(|p| !p.complete);
            let abbreviated = if pure_abbreviated || shuangpin_abbr_fair {
                0
            } else {
                abbreviated_count(&patterns)
            };
            let shuangpin_abbr_penalty = if shuangpin_abbr_fair {
                crate::engine::query::shuangpin_abbr_reading_penalty(segmentation, false)
            } else {
                0.0
            };
            // 双拼下能进入切分列表的含简拼读法来自断尾兜底或「始终允许简拼」，不是全拼把完整音节拆碎，
            // 不标成 `split`，免得被 `arrange` 按全拼编辑距离扔到生僻单字之后
            let whole_split = clean
                && self.shuangpin.is_none()
                && segmentation.syllables.iter().any(|x| !x.complete);
            if !whole_split && let Some(words) = self.learner.user_words() {
                user_words.extend(
                    words
                        .lookup_pattern_alt(&positions)
                        .into_iter()
                        .filter(|hit| hit.exact)
                        .map(|hit| (hit.text, hit.pinyin)),
                );
            }
            // 末音节读成它的模糊音写法（`zi` 开 z-zh 读成 zhi）也算打完的末音节：否则模糊音命中的常用字
            // 全排在原样读音的几百个生僻字之后，预选还会把它们砍掉（`li` 开 n-l 的 你 进不了前 500）
            let mut last_readings = if last.complete {
                self.fuzzy.readings(&last.text)
            } else {
                Vec::new()
            };
            last_readings.extend(spatial_last);
            let has_tones = !parsed.tones.is_empty();
            let has_weights = self.learner.has_weights();
            let has_user_words = !user_words.is_empty();
            let has_alternatives = positions.iter().any(|p| p.len() > 1);
            let mixed_key = parsed.mixed_readings.then(|| segmentation.joined(""));
            let mixed_abbr_key = mixed_key
                .as_deref()
                .filter(|_| segmentation.syllables.iter().any(|s| !s.complete))
                .map(|key| format!("{ABBREVIATION_CHOICE_PREFIX}{key}"))
                .filter(|key| self.learner.has_choices_for(key));
            let seg_coverage = covered_keys(count, segmentation.letters());
            let should_keep_stream = |item: &Scored<'_>| {
                let is_first_single =
                    whole > first && item.coverage == first && item.hit.text.chars().count() == 1;
                if is_first_single {
                    return true;
                }
                if has_user_words
                    && item.hit.exact
                    && !item.split
                    && user_words.contains(&(item.hit.text, item.hit.pinyin))
                {
                    return true;
                }
                if !stream_has_choice {
                    return false;
                }
                let covered = if shuangpin_corrected {
                    item.coverage
                } else {
                    parsed
                        .correction
                        .as_ref()
                        .map_or(item.coverage, |c| c.edit.to_original(item.coverage))
                };
                let lit = literal_has_choice.get(covered).copied().unwrap_or(false)
                    && letters
                        .get(..covered)
                        .is_some_and(|input| self.learner.choice_weight(input, item.hit.text) > 0);
                let abbr = abbr_has_choice.get(covered).copied().unwrap_or(false)
                    && abbreviation_keys
                        .get(covered)
                        .is_some_and(|key| self.learner.choice_weight(key, item.hit.text) > 0);
                lit || abbr
            };
            // 流式遍历词库并分批原地预选：避免单字母/大简拼（如 `z` 命中 3.4 万条）分配多份数 MB 临时大堆；
            // 大词库的更长前缀词每次只取词频最高的一批（精确词全留），已经攒够整页精确词后不再取更长词。
            let cap = if first_tier_exact >= MAX_CANDIDATES {
                0
            } else {
                CANDIDATE_LOOKUP_CAP
            };
            let mut exact_here = 0usize;
            self.visit_all_with_cap(&positions, cap, |hit| {
                if hit.exact && !hit.secondary {
                    exact_here += 1;
                }
                if let Some(key) = mixed_key.as_deref() {
                    let weight = self.learner.choice_weight(key, hit.text);
                    if weight > 0 {
                        let entry = mixed_choices.entry((hit.text, hit.pinyin)).or_insert(0);
                        *entry = (*entry).max(weight);
                    }
                }
                if let Some(abbr_key) = mixed_abbr_key.as_deref() {
                    let weight = self.learner.choice_weight(abbr_key, hit.text);
                    if weight > 0 {
                        let entry = mixed_abbr_choices
                            .entry((hit.text, hit.pinyin))
                            .or_insert(0);
                        *entry = (*entry).max(weight);
                    }
                }
                let (typed_last, fuzzy_last, last_syllable) = if last.complete {
                    let last_syllable = hit.syllables().nth(count - 1);
                    let typed_last = last_syllable == Some(patterns[count - 1].text);
                    let fuzzy_last = !typed_last
                        && last_syllable.is_some_and(|syllable| {
                            let target = canonical_syllable(syllable);
                            last_readings
                                .iter()
                                .any(|r| canonical_syllable(r) == target)
                        });
                    (typed_last, fuzzy_last, last_syllable)
                } else {
                    (false, false, None)
                };
                let mut penalty = if has_alternatives {
                    expanded.penalty(hit.syllables())
                } else {
                    0.0
                } + shuangpin_abbr_penalty;
                // `fan` 是 `fang` 的前缀，按前缀查到的 放 不带模糊音的扣分；当作 an-ang 的读法就该扣
                if fuzzy_last
                    && let Some(syllable) = last_syllable
                    && expanded.cost(count - 1, syllable) == 0.0
                {
                    penalty += FUZZY_PENALTY;
                }
                // 用户词至少算选过一次：简拼命中几万条时预选按词频会把它砍掉
                let user_word = has_user_words
                    && hit.exact
                    && !whole_split
                    && user_words.contains(&(hit.text, hit.pinyin));
                let learned_weight = if has_weights {
                    self.learner.weight(hit.text)
                } else {
                    0
                };
                let tone_cost = if has_tones {
                    crate::zhuyin::tone::cost(hit.text, hit.syllables(), &parsed.tones)
                } else {
                    0
                };
                scored.push(Scored {
                    hit,
                    full_last: !shuangpin_abbr_fair && (typed_last || fuzzy_last),
                    coverage: seg_coverage,
                    abbreviated,
                    weight: learned_weight.max(u32::from(user_word)),
                    penalty,
                    tone_cost,
                    split: whole_split,
                });
                if allow_stream_compact && scored.len() >= next_compact_at {
                    compact_stream_scored(&mut scored, &mut compact_scratch, should_keep_stream);
                    next_compact_at = scored.len().saturating_add(STREAM_COMPACT_AT);
                }
            });
            first_tier_exact += exact_here;
            // 输入的前缀也出候选（`kaifazhe` → 开发、开），否则长句没法逐词上屏。
            // 只收音节数正好等于前缀长度的词，更长的词会与输入后面的音节冲突。
            // 前缀不含最后一个位置，因此可复用上面的扩展结果。
            // 混输只从主切分产前缀：别的读法的短前缀（`banben` 的 ba）会把学习记录套到整段输入上，
            // 只读开头一个音节的词就这样越过盖住整段的词（#374）
            if !parsed.mixed_readings || index == 0 {
                for prefix_len in (1..count).rev() {
                    let prefix = &patterns[..prefix_len];
                    let prefix_letters: usize = prefix.iter().map(|p| p.text.len()).sum();
                    let abbreviated = if pure_abbreviated {
                        0
                    } else {
                        abbreviated_count(prefix)
                    };
                    let prefix_coverage = covered_keys(prefix_len, prefix_letters);
                    let prefix_split = whole_split
                        || (self.shuangpin.is_none()
                            && has_unsplit_prefix
                            && prefix.iter().any(|p| !p.complete));
                    let key = pattern_key(prefix);
                    if !parsed.mixed_readings {
                        if !emitted_prefixes.insert((
                            key,
                            prefix_coverage,
                            abbreviated,
                            prefix_split,
                        )) {
                            continue;
                        }
                        self.visit_exact_all(&positions[..prefix_len], |hit| {
                            let learned_weight = if has_weights {
                                self.learner.weight(hit.text)
                            } else {
                                0
                            };
                            let penalty = if has_alternatives {
                                expanded.penalty(hit.syllables())
                            } else {
                                0.0
                            };
                            let tone_cost = if has_tones {
                                crate::zhuyin::tone::cost(hit.text, hit.syllables(), &parsed.tones)
                            } else {
                                0
                            };
                            scored.push(Scored {
                                // 对整个输入来说它不是精确命中，只是覆盖了前面一部分
                                hit: Match {
                                    exact: false,
                                    ..hit
                                },
                                full_last: true,
                                coverage: prefix_coverage,
                                abbreviated,
                                weight: learned_weight,
                                penalty,
                                tone_cost,
                                // 拆开的读法的前缀也算拆开的（`shi sha n` 的 是啥）；同一个词从全是完整音节的切法也命中时那条排在前面
                                split: prefix_split,
                            });
                            if allow_stream_compact && scored.len() >= next_compact_at {
                                compact_stream_scored(
                                    &mut scored,
                                    &mut compact_scratch,
                                    should_keep_stream,
                                );
                                next_compact_at = scored.len().saturating_add(STREAM_COMPACT_AT);
                            }
                        });
                    } else {
                        let hits = memo
                            .entry(key)
                            .or_insert_with(|| self.lookup_exact_all(&positions[..prefix_len]));
                        let prefix_key: String = prefix.iter().map(|p| p.text).collect();
                        self.note_mixed_choices(&prefix_key, hits, &mut mixed_choices);
                        for hit in hits.iter().copied() {
                            scored.push(Scored {
                                hit: Match {
                                    exact: false,
                                    ..hit
                                },
                                full_last: true,
                                coverage: prefix_coverage,
                                abbreviated,
                                weight: self.learner.weight(hit.text),
                                penalty: expanded.penalty(hit.syllables()),
                                tone_cost: crate::zhuyin::tone::cost(
                                    hit.text,
                                    hit.syllables(),
                                    &parsed.tones,
                                ),
                                split: prefix_split,
                            });
                        }
                    }
                }
            }
        }
        drop(memo);
        drop(emitted_prefixes);
        drop(compact_scratch);
        let lookup = start.elapsed();

        LookupOutput {
            scored,
            user_words,
            mixed_choices,
            mixed_abbr_choices,
            whole,
            first,
            clean,
            shuangpin_corrected,
            letters,
            abbreviation_keys,
            literal_has_choice,
            abbr_has_choice,
            stream_has_choice,
            lookup,
        }
    }

    /// 混输时按某条读法的全拼键查这些命中的选择权重，同一个词在几条读法下取大者记进 `into`。
    fn note_mixed_choices<'a>(
        &self,
        key: &str,
        hits: &[Match<'a>],
        into: &mut HashMap<(&'a str, &'a str), u32>,
    ) {
        for hit in hits {
            let weight = self.learner.choice_weight(key, hit.text);
            if weight > 0 {
                let entry = into.entry((hit.text, hit.pinyin)).or_insert(0);
                *entry = (*entry).max(weight);
            }
        }
    }
}
