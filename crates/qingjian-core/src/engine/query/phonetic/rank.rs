//! 拼音查词第三阶段：候选预选与排序、辅码过滤、附加候选拼装与 Query 收尾。

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::time::Instant;

use crate::correction::edit_distance;
use crate::engine::decoded::raw_keys;
use crate::engine::digit_context;
use crate::engine::query::chinese_candidate;
use crate::engine::query::phonetic::CHOICE_TIERS;
use crate::engine::query::phonetic::extras::Extras;
use crate::engine::query::phonetic::lookup::LookupOutput;
use crate::engine::query::phonetic::parse::ParsedPhonetic;
use crate::engine::{Learner, MAX_CANDIDATES};
use crate::ranking::{Scored, SplitProximity};
use crate::{Candidate, CandidateList, Engine, Query, Timings, ranking};

impl Engine {
    pub(super) fn rank_and_finish_phonetic(
        &self,
        parsed: ParsedPhonetic,
        lookup_out: LookupOutput<'_>,
        keys: &str,
        rest: String,
        aux_code: Option<&str>,
    ) -> Query {
        let LookupOutput {
            mut scored,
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
        } = lookup_out;

        // 盖住整段的用户词当作在这串键下选过一次（自造词选一次之后用简拼 `ss` 的 屎山 也排在前面），
        // 只取用得最多的几个：简拼能对上十几个自造词，全提上来又会把单字挤到几页之后；高意图用户词优先于系统自动造词
        let mut lifted: Vec<(&str, &str)> = user_words.into_iter().collect();
        lifted.sort_by_key(|&(text, pinyin)| {
            (
                self.learner.is_auto_user_word(text),
                Reverse(self.learner.weight(text)),
                text,
                pinyin,
            )
        });
        lifted.truncate(ranking::USER_WORDS_BEFORE_SINGLES);

        let start = Instant::now();
        // 再往后翻也翻不到的候选不必再造：单字母简拼能命中两万个词，排完序只留前面这些。
        // 同输入串（候选覆盖的那段字母）下选过的优先；上下文是上一个上屏的词（句首为 None）：
        // `ba` 在「做了」后面出 吧、句首出 把
        let log_total = (self.total_frequency() as f64).max(1.0).ln();
        // 混输的 coverage 是敲的键数，选择记录按去 `'` 的字母串存：先把键偏移换算成字母偏移
        let letters_before_key: Vec<usize> = if parsed.mixed_readings {
            let mut counts = Vec::with_capacity(keys.len() + 1);
            let mut count = 0;
            counts.push(0);
            for c in keys.chars() {
                if c != '\'' {
                    count += 1;
                }
                counts.push(count);
            }
            counts
        } else {
            Vec::new()
        };
        let any_choice_possible = !lifted.is_empty()
            || !mixed_choices.is_empty()
            || !mixed_abbr_choices.is_empty()
            || stream_has_choice;
        // 有不拆音节、盖住整段的词时，拆开完整音节产生的短前缀（`gongfang` → `g…` 个/给、`g… o` 乖哦）
        // 不继承单/双字母选词记录；没有这种词时拆开的读法本来就当词排（见 `ranking::arrange`），照常认记录。
        // 只读到首音节的多字词（`jietu` 按 `ji e tu` 读出的 饥饿）也是拆开了首音节，一样不继承在 `jie` 下的记录
        let worded = scored
            .iter()
            .any(|item| !item.split && item.coverage >= whole);
        let splits_first = |item: &Scored<'_>| {
            item.split || (item.coverage <= first && item.hit.text.chars().count() > 1)
        };
        // 真在这串键下的选择排在前面；全拼选过按简拼记的、当作选过的用户词排在没选过的词前面、真选过的后面。
        // 完整全拼下无原样整词时，拆读产生的多字部分前缀（`yanpai` 拆出的 `y… an` 议案、`ya n…` 亚诺）
        // 同样不继承 `y` / `ya` / `yan` 等短键记录，防止在预选与排序里借短键权重越级或洗白补充词库标记
        let choice = |item: &Scored<'_>| {
            let suppress_split = (worded && item.coverage < whole && splits_first(item))
                || (clean
                    && item.split
                    && item.coverage < whole
                    && item.hit.text.chars().count() > 1);
            if !any_choice_possible || suppress_split {
                return 0;
            }
            let covered = if shuangpin_corrected {
                item.coverage
            } else {
                parsed
                    .correction
                    .as_ref()
                    .map_or(item.coverage, |c| c.edit.to_original(item.coverage))
            };
            let covered = if parsed.mixed_readings {
                letters_before_key
                    .get(covered)
                    .copied()
                    .unwrap_or(letters.len())
            } else {
                covered
            };
            let user_word = !lifted.is_empty()
                && item.hit.exact
                && !item.split
                && lifted.contains(&(item.hit.text, item.hit.pinyin));
            let chosen = if literal_has_choice.get(covered).copied().unwrap_or(false) {
                letters
                    .get(..covered)
                    .map_or(0, |input| self.learner.choice_weight(input, item.hit.text))
            } else {
                0
            };
            let chosen = if parsed.mixed_readings {
                chosen.max(
                    mixed_choices
                        .get(&(item.hit.text, item.hit.pinyin))
                        .copied()
                        .unwrap_or(0),
                )
            } else {
                chosen
            };
            let by_full_pinyin = if abbr_has_choice.get(covered).copied().unwrap_or(false) {
                abbreviation_keys
                    .get(covered)
                    .map_or(0, |key| self.learner.choice_weight(key, item.hit.text))
            } else {
                0
            }
            .max(if parsed.mixed_readings {
                mixed_abbr_choices
                    .get(&(item.hit.text, item.hit.pinyin))
                    .copied()
                    .unwrap_or(0)
            } else {
                0
            })
            .max(u32::from(user_word));
            chosen.saturating_mul(CHOICE_TIERS) + by_full_pinyin.min(CHOICE_TIERS - 1)
        };
        // 紧接着数字时，单位词的选择次数按同音里选得最多的算，先后由得分定：选择次数不分前面有没有数字，
        // 平时常打的 好、可 会一直压着 号、克
        let most_chosen = self.has_adjacent_number().then(|| {
            scored
                .iter()
                .filter(|item| item.coverage >= whole)
                .map(choice)
                .max()
                .unwrap_or(0)
        });
        // 多音节输入时首音节的单字（含次优完整切分的更短首音节如 `fangan` 的 `fan`）单独排、单独留名额：
        // 简拼 `ss` 读得出几万个两字词，合在一起预选会把单字全砍掉；且不能让短首音节单字挤进词组占位
        let mut singles = Vec::new();
        if whole > first {
            let (chars, rest): (Vec<_>, Vec<_>) = scored
                .into_iter()
                .partition(|item| item.coverage <= first && item.hit.text.chars().count() == 1);
            singles = chars;
            scored = rest;
        }
        let context = |item: &Scored<'_>| {
            let score = self.word_log_prob(&item.hit, log_total);
            let unit = most_chosen.filter(|_| {
                clean
                    && !item.split
                    && item.hit.exact
                    && !item.hit.secondary
                    && item.full_last
                    && item.coverage >= whole
                    && !item.altered()
                    && item.abbreviated == 0
                    && item.tone_cost == 0
                    && digit_context::is_unit(item.hit.text)
            });
            match unit {
                Some(most_chosen) => (
                    choice(item).max(most_chosen),
                    score + digit_context::DIGIT_UNIT_BONUS,
                ),
                None => (choice(item), score),
            }
        };
        let whole_char = |item: &Scored<'_>| item.is_whole_char(whole);
        // 这串键下选过的词不进预选，并按主词库的词排：预选只看结构与词频，排序先比是不是主词库，
        // `ss` 选过几次的 屎山（知意词表里的词，低主词库一档）会排在几千个主词库两字词后面被截掉，轮不到按选择次数排；
        // 辅码态码段非空时同样在截断前先筛出命中码的候选（#1195），简拼命中上万条时 500 位外的辅码匹配词才不会被砍掉
        let rank_group = |items: &mut Vec<Scored<'_>>, limit: usize| {
            if !any_choice_possible {
                ranking::rank_keeping(items, limit, whole_char, context);
                return;
            }
            let (mut chosen, rest): (Vec<_>, Vec<_>) = std::mem::take(items)
                .into_iter()
                .partition(|item| choice(item) > 0);
            for item in &mut chosen {
                item.hit.secondary = false;
            }
            *items = rest;
            ranking::rank_keeping(items, limit, whole_char, context);
            if !chosen.is_empty() {
                items.extend(chosen);
                ranking::rank_keeping(items, limit, whole_char, context);
            }
        };
        let rank_keeping_chosen = |items: &mut Vec<Scored<'_>>, limit: usize| match aux_code {
            Some(code) if !self.aux_weighting => {
                items.retain(|item| self.matching_code(item.hit.text, code).is_some());
                rank_group(items, limit);
            }
            Some(code) => {
                let (mut matched, mut unmatched): (Vec<_>, Vec<_>) = std::mem::take(items)
                    .into_iter()
                    .partition(|item| self.matching_code(item.hit.text, code).is_some());
                rank_group(&mut matched, limit);
                rank_group(&mut unmatched, limit);
                matched.extend(unmatched);
                *items = matched;
            }
            None => rank_group(items, limit),
        };
        rank_keeping_chosen(&mut scored, MAX_CANDIDATES);
        rank_keeping_chosen(&mut singles, ranking::FIRST_SYLLABLE_CHARS_KEPT);
        // 同一个字别的切分也读得出（`kaif` 的 开 既是 kai 也是 k… a i f 的前缀），只留单字那条
        let chars: HashSet<&str> = singles.iter().map(|item| item.hit.text).collect();
        scored.retain(|item| !chars.contains(item.hit.text));
        scored.append(&mut singles);
        // 末尾只敲了个没打完的音节（`woganj` 的 j）时，盖住前面完整音节的词（我敢）也算整词；
        // 有一种全是完整音节的切法时（`mingtia` 读得成 ming ti a）末尾不算没打完
        let complete = if clean {
            whole
        } else {
            parsed.segmentations.first().map_or(whole, |segmentation| {
                let syllables = if segmentation.last_is_partial() {
                    segmentation.syllables.len().saturating_sub(1)
                } else {
                    segmentation.syllables.len()
                };
                parsed.span(0, syllables)
            })
        };
        // 拆开音节的读法先比与敲入等长开头的编辑距离（`nihao` 的 你喝），通过后再比完整读音与整串的距离（`wodei` 的 我的）
        let typed: String = parsed
            .segmentations
            .first()
            .map_or_else(String::new, |segmentation| {
                segmentation
                    .syllables
                    .iter()
                    .map(|x| x.text.as_str())
                    .collect()
            });
        let split_proximity = |item: &Scored<'_>| {
            let reading: String = item.hit.syllables().collect();
            let prefix = typed
                .get(..reading.len().min(typed.len()))
                .unwrap_or(&typed);
            if edit_distance(&reading, prefix) > 1 {
                return SplitProximity::Far;
            }
            if edit_distance(&reading, &typed) <= 1 {
                SplitProximity::NearWhole
            } else {
                SplitProximity::NearPrefix
            }
        };
        ranking::arrange(
            &mut scored,
            whole,
            complete,
            first,
            clean,
            |item| choice(item) > 0,
            split_proximity,
        );
        if self.shuangpin.is_some() && self.shuangpin_abbreviation && whole == first {
            ranking::interleave_shuangpin_abbr_words(&mut scored, |item| choice(item) > 0);
        }
        // 辅码态：词库候选逐个问「有没有以码段开头的码」，命中的按「完全匹配码 > 码长降序 >
        // 原词频序」排到前面（stable sort 保住 rank 排好的原序），无码的词与码段一个都没命中时
        // 的原候选在 `aux_code_weighting` 开启时一条不少地接在后面。
        // 码段为空（刚敲下触发键）时不过滤，候选与纯拼音态一模一样。
        let mut items: Vec<Candidate> = Vec::with_capacity(scored.len());
        match aux_code {
            // 码段空着：首条码只在显示开关开着或已在辅码态时挂，否则不逐候选查码
            None => items.extend(scored.into_iter().map(|item| {
                let first = if self.aux_show || self.aux_code.is_some() {
                    self.matching_code(item.hit.text, "")
                } else {
                    None
                };
                chinese_candidate(&item, first.as_deref())
            })),
            Some(code) => {
                let mut kept: Vec<(usize, Cow<'_, str>)> = scored
                    .iter()
                    .enumerate()
                    .filter_map(|(index, item)| {
                        self.matching_code(item.hit.text, code)
                            .map(|hit| (index, hit))
                    })
                    .collect();
                kept.sort_by(|a, b| {
                    (b.1.len() == code.len())
                        .cmp(&(a.1.len() == code.len()))
                        .then_with(|| b.1.len().cmp(&a.1.len()))
                });
                if kept.is_empty() {
                    // 码段一个码都对不上。缺省到此为止（码段是过滤器）；打开
                    // `[general] aux_code_weighting` 才按音节拼提示 —— `fuma;fuzhu` 是「辅」
                    // 也在 辅助 里，`fuma;chefu` 是「辅」＝车＋甫。
                    if self.aux_weighting {
                        let best = &parsed.segmentations[0];
                        items.extend(self.hinted_candidates(&scored, best, code));
                    }
                } else {
                    items.extend(
                        kept.into_iter()
                            .map(|(index, hit)| chinese_candidate(&scored[index], Some(&hit))),
                    );
                }
                // 打开 `[general] aux_code_weighting` 时码段只「加一列」，不筛候选：
                // 对不上码的原候选一个都不少，排到后面去 —— 码段的解释猜错（`zhenge;zhenye`）
                // 时整列空掉比给错更糟。缺省不补尾，与筛选一致。
                if self.aux_weighting {
                    tracing::debug!(code = %code, scored = scored.len(), items = items.len(), "辅码态候选");
                    let rest: Vec<Candidate> = scored
                        .iter()
                        .filter(|item| !items.iter().any(|shown| shown.text == item.hit.text))
                        .map(|item| chinese_candidate(item, None))
                        .collect();
                    items.extend(rest);
                }
            }
        }
        // 附加候选（英文尾段与补全、快捷、整句、emoji）都没有码：码段非空时排不进码那一列，一律不出
        if aux_code.is_none() {
            self.insert_phonetic_extras(
                &mut items,
                &Extras {
                    segmentations: &parsed.segmentations,
                    raw_segmentations: &parsed.raw_segmentations,
                    raw_tail_empty: parsed.raw_tail_empty,
                    keys,
                    decoded: parsed.decoded().is_some(),
                    inner_unlikely: parsed.inner_unlikely,
                    trailing_single: parsed.trailing_single,
                    unlikely: parsed.unlikely,
                    clean: parsed.correction.is_none(),
                    tail_empty: parsed.tail.is_empty(),
                    english_tail: parsed.english_tail.as_ref(),
                    head_wins: parsed.head_wins,
                },
            );
        }
        let rank = start.elapsed();

        let ParsedPhonetic {
            readings,
            english_tail,
            head_wins,
            shuangpin_head_decoded,
            segmentations,
            tail,
            sources,
            correction,
            parse,
            ..
        } = parsed;
        let decoded = readings.first();
        // 按头段算时英文尾段不参与拼音候选，显示上跟在切分后面：`wo'xiang'xue'hao'rust`
        let tail = english_tail
            .as_ref()
            .filter(|_| head_wins)
            .map_or(tail, |t| keys[t.head_len..].to_owned());
        let primary_reading = sources
            .first()
            .and_then(|&index| readings.get(index))
            .or(decoded);
        let raw_display =
            self.shuangpin_raw_display(items.first(), || match &shuangpin_head_decoded {
                Some(head) => (format!("{}'{tail}", head.marked_raw()), false),
                None => raw_keys(primary_reading, keys),
            });
        let typed_display = if correction.is_some() {
            None
        } else if let Some(head_decoded) = shuangpin_head_decoded {
            Some(format!("{}'{tail}", head_decoded.marked()))
        } else {
            primary_reading.map(crate::engine::decoded::EngineDecoded::marked)
        };
        let typed_case =
            (decoded.is_none() && correction.is_none() && self.composition.has_shifted())
                .then(|| self.composition.typed_scope());
        Query {
            segmentations,
            spelled: 0,
            candidates: CandidateList { items },
            tail,
            text: self.composition.text().to_owned(),
            cursor: self.composition.cursor(),
            rest,
            decoded_keys: self.shuangpin.is_some() || self.zhuyin,
            shuangpin_raw_preedit: self.shuangpin.is_some() && self.shuangpin_raw_preedit,
            shuangpin_raw_window: self.shuangpin.is_some() && self.shuangpin_raw_window,
            raw_display,
            typed_display,
            typed_case,
            pinyin_choices: Vec::new(),
            correction,
            aux: self.aux_segment(),
            syllable_aux: Vec::new(),
            held: String::new(),
            timings: Timings {
                parse,
                lookup,
                rank,
            },
        }
    }
}
