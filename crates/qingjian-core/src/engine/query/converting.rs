//! 整句候选：把词图里重排过的前几条路径变成候选，以及整句转换本身。

use crate::engine::choice::char_emission;
use crate::engine::keys::{choice_key, reads_as_typed};
use crate::engine::query::{EnglishTail, leading_english};
use crate::engine::rescoring::FUSION_RESCORED;
use crate::engine::{
    ALTERNATE_MIN_SYLLABLES, CHOICE_SENTENCE_CANDIDATES, Learner, RESCORE_PATHS,
    SENTENCE_CANDIDATES, TIED_SEGMENTATIONS,
};
use crate::sentence::{Conversion, GenerationMode};
use crate::{Candidate, CandidateKind, Engine, Segmentation, parser, sentence};

/// 纯简拼字节偏移 DAG 里双字母声母边（`zh` / `ch` / `sh`，吃 2 键产 1 音节）的均衡代价：
/// 拆成两个单字母声母（`z + h` / `c + h` / `s + h`）会多出 1 个音节（多 0–1 次 bigram 转移，约 −5 到 −7）；
/// 给双字母声母边扣这个代价后，双声母能凑出高频词（`wbsh` → 我不是）时仍稳居第一，
/// 凑不出时拆成两声母的通顺长句（`wxqsh` → 我想去上海、`jtqsh` → 今天去上海）可以胜出。
const DIGRAPH_INITIAL_PENALTY: f64 = 3.0;

/// 纯简拼整句走字节偏移 DAG 的最短按键数：3 字母含 `zh/ch/sh`（`csh`、`bzh`、`dsh`）主要在打 2–3 字词，
/// 词级已按上下文分公平竞争，不必用 DAG 拼出「从上海」「年之后」这类整句压过词级首选。
const MIN_ABBR_LATTICE_LETTERS: usize = 4;

/// 两字词库整词在这串键下至少选过这么多次，才压过本地 Viterbi 整句：既防止单次误选把上下文两字整句
///（`shiyong` 的 是用）锁死，又保证用户反复选择的两字词（`yijie` 的 已接、`weixin` 的 微信）能稳居首选。
const CHOSEN_TWO_CHAR_WORD_MIN_CHOICES: u32 = 2;

impl Engine {
    /// 整句候选。没有英文尾段时是整段拼音的转换（[`Self::plain_sentence`]），排在开头的英文候选之后。
    /// 有英文尾段且英文读法胜出（`head_wins`）时，头段的转换加上那个词排第一（`woxiangxuehaorust` → 我想学好rust），
    /// 整段也能读成拼音的再把拼音读法的整句放在第二；英文读法输了就不出（`diaoyong` 不出 掉Yong），
    /// 免得把真正要的候选往后挤。
    /// `typos` 为假时词图里不加敲错边（整段一处编辑的纠错已经生效，不在纠正后的拼音上再猜第二处）。
    pub(in crate::engine) fn insert_sentence(
        &self,
        items: &mut Vec<Candidate>,
        segmentations: &[Segmentation],
        typos: bool,
        english_tail: Option<&EnglishTail>,
        head_wins: bool,
    ) {
        // 用户用隔音符封出来的零声母简写（`e'liao` 的 `e`）不出整句：这种打法就是「我要一个词」，
        // 用它拼整句净是「嗯聊」这类东西，还会把 饵料 那样的词挤到第二。
        if segmentations
            .iter()
            .any(|s| s.syllables.iter().any(|x| x.implied_separate))
        {
            return;
        }
        let Some((best, best_conversion)) =
            self.sentence_segmentation_with_best(segmentations, typos)
        else {
            return;
        };
        let keys = self.composition.scope();
        match english_tail {
            Some(tail) if head_wins => {
                if let Some(mixed) = self.mixed_sentence(best, tail, typos) {
                    items.insert(0, mixed);
                }
                // 整段读成拼音的那条本来就是「另一种读法」，只给一条：与比分时同一种切分，取原样读的那条（第二条是纠正）。
                // 英文尾胜出时词级只查了头段拼音，整段最优路径恰好是主词库里的单整词（如 `nailong` → 奶龙）时，
                // `plain_sentence` 会误以为词级已出而返回空，这里补回（或从头段长补全里提上来）放到第二位，避免候选沉底或蒸发。
                let segmentations = self.segment(keys).ok();
                if tail.competes
                    && let Some((full, full_conversion)) = segmentations
                        .as_deref()
                        .and_then(|s| self.sentence_segmentation_with_best(s, typos))
                    && let Some(plain) = self
                        .plain_sentence(items, full, typos, false, full_conversion)
                        .into_iter()
                        .next()
                        .or_else(|| self.plain_word_fallback(items, full))
                {
                    let position = items.len().min(1);
                    items.insert(position, plain);
                }
            }
            _ => {
                // 整段本身就是英文词（`database`）：备选整句会把那条英文候选再往后挤，只给一条
                let alternates = !self.scope_is_english_word();
                let sentences =
                    self.plain_sentence(items, best, typos, alternates, best_conversion);
                let position = leading_english(items);
                // 词图读不通整段时模型直接生成的整句排在词图那几条前面：这时词图给的是把英文段
                // 硬读成拼音的结果（`yongdockerbushuhenfangbian` → 用的哦乘客仍不熟很方便），排它前面没有可惜的
                // `typos` 为假就是拼写纠错已经生效（见调用处），那时 `best` 是纠正后的切分
                // 接了生成器时拼音干净的输入也是生成的在前，没打完、纠正过的词图在前（见 `generated_sentence_candidates`）
                let (generated, lead, gen_mode, gen_clean) =
                    self.generated_sentence_candidates(best, keys, !typos, &sentences);
                let mut sentences = sentences;
                let mut ordered: Vec<Candidate> = Vec::new();
                let mixed = !generated.is_empty();
                let can_fuse = gen_clean
                    && mixed
                    && !self.language_model.is_empty()
                    && generated.iter().all(|(_, s)| s.is_finite());
                if can_fuse {
                    ordered = self.fuse_generated_and_lattice(
                        items, position, best, keys, gen_mode, generated, sentences, !lead,
                    );
                } else {
                    if !lead {
                        // 词图没出整句时生成的跟在原来排第一的那个候选后面
                        if !sentences.is_empty() {
                            ordered.push(sentences.remove(0));
                        } else if position < items.len() {
                            ordered.push(items.remove(position));
                        }
                    }
                    // 不融合时只取前 2 条生成整句
                    for (g, _) in generated.into_iter().take(2) {
                        if items.iter().chain(ordered.iter()).any(|c| c.text == g.text) {
                            continue;
                        }
                        match sentences.iter().position(|c| c.text == g.text) {
                            Some(i) => ordered.push(sentences.remove(i)),
                            None => ordered.push(g),
                        }
                    }
                    ordered.extend(sentences);
                }
                // 整段候选共用同一套选择记忆（字面键与纠正后读音取大者）：
                // 1. 整句与生成整句列表内部先把用户显式选得更多的候选提到首位（在截断 SENTENCE_CANDIDATES 之前）；
                // 2. 再决定词级首选是否留在首条整句之前（见 `chosen_word_beats_sentence`）。
                let letters = choice_key(keys, keys.len());
                let best_letters = best.joined("");
                let choice_of = |text: &str| {
                    let literal = self.learner.choice_weight(&letters, text);
                    if best_letters != letters {
                        literal.max(self.learner.choice_weight(&best_letters, text))
                    } else {
                        literal
                    }
                };
                self.promote_chosen_sentence(&mut ordered, &choice_of);
                if mixed {
                    // 生成的加词图的整句一起最多 SENTENCE_CANDIDATES 条，不把第一页的词挤走（#769）
                    let mut kept = 0;
                    ordered.retain(|c| {
                        if !matches!(c.kind, CandidateKind::Sentence | CandidateKind::Generated) {
                            return true;
                        }
                        kept += 1;
                        kept <= SENTENCE_CANDIDATES
                    });
                }
                let lead_choice = ordered.first().map_or(0, |s| choice_of(&s.text));
                let word_first = items.get(position).is_some_and(|c| {
                    c.syllables.len() == best.syllables.len()
                        && self.chosen_word_beats_sentence(c, choice_of(&c.text), lead_choice)
                });
                let position = position + usize::from(word_first);
                for (offset, candidate) in ordered.into_iter().enumerate() {
                    items.insert((position + offset).min(items.len()), candidate);
                }
            }
        }
    }

    /// 将 P2C 生成候选（带精确 `p2c_score`）与词图章句三元候选合并到同一候选池，
    /// 对未出现在 P2C 束里的词图候选复用前缀 KV 补算同口径 P2C 分，再以
    /// `p2c_score + α · trigram_lm_score + lattice_bonus` 联合排序。
    ///
    /// `lattice_first` 为真（短输入，见 `GENERATED_LEAD_MIN_SYLLABLES`）时词图首条整句、没有就词级首选原样排第一，
    /// 词级候选也不被拉进池子：它们带着词频与个人习惯，短输入上生成器读不准；池子只排生成整句与其余词图整句。
    #[allow(clippy::too_many_arguments)]
    fn fuse_generated_and_lattice(
        &self,
        items: &mut Vec<Candidate>,
        position: usize,
        best: &Segmentation,
        keys: &str,
        mode: GenerationMode,
        generated: Vec<(Candidate, f64)>,
        mut sentences: Vec<Candidate>,
        lattice_first: bool,
    ) -> Vec<Candidate> {
        struct FusionItem {
            candidate: Candidate,
            p2c_score: Option<f64>,
        }

        let mut pool: Vec<FusionItem> = Vec::with_capacity(generated.len() + sentences.len() + 1);
        let target_len = best.syllables.len();
        let head = if !lattice_first {
            None
        } else if !sentences.is_empty() {
            Some(sentences.remove(0))
        } else if position < items.len() {
            Some(items.remove(position))
        } else {
            None
        };

        // 若词图因「整段就是词库单整词」未出整句，仅当首位整词尚未被用户学过时才纳入融合池；
        // 用户学过或自造的单整词保持留在首位，不被静态 P2C 压下去。
        if !lattice_first
            && sentences.is_empty()
            && position < items.len()
            && items[position].kind == CandidateKind::Chinese
            && items[position].syllables.len() == target_len
            && self.learner.weight(&items[position].text) == 0
            && !self.is_user_word(&items[position])
        {
            let word = items.remove(position);
            pool.push(FusionItem {
                candidate: word,
                p2c_score: None,
            });
        }

        // 先收 P2C 生成候选；若词图里已有同文本则改用词图那条（保留读音，上屏可学）
        for (g, score) in generated {
            if head.as_ref().is_some_and(|h| h.text == g.text) {
                continue;
            }
            if let Some(existing) = pool.iter_mut().find(|item| item.candidate.text == g.text) {
                existing.p2c_score = Some(score);
                continue;
            }
            if let Some(i) = sentences.iter().position(|c| c.text == g.text) {
                pool.push(FusionItem {
                    candidate: sentences.remove(i),
                    p2c_score: Some(score),
                });
                continue;
            }
            if let Some(i) = items.iter().position(|c| c.text == g.text) {
                if !lattice_first
                    && items[i].kind == CandidateKind::Chinese
                    && items[i].syllables.len() == target_len
                {
                    let word = items.remove(i);
                    pool.push(FusionItem {
                        candidate: word,
                        p2c_score: Some(score),
                    });
                }
                continue;
            }
            pool.push(FusionItem {
                candidate: g,
                p2c_score: Some(score),
            });
        }

        // 补入剩余词图整句（不与已有 items / pool 重复）
        for s in sentences {
            if items
                .iter()
                .chain(head.iter())
                .chain(pool.iter().map(|x| &x.candidate))
                .any(|c| c.text == s.text)
            {
                continue;
            }
            pool.push(FusionItem {
                candidate: s,
                p2c_score: None,
            });
        }

        // 为没进束的前几条词图候选补算同口径 P2C 分（复用前缀 KV，约 1ms）
        let missing_indices: Vec<usize> = pool
            .iter()
            .enumerate()
            .filter(|(_, item)| item.p2c_score.is_none())
            .take(FUSION_RESCORED)
            .map(|(idx, _)| idx)
            .collect();
        if !missing_indices.is_empty() {
            let texts: Vec<&str> = missing_indices
                .iter()
                .map(|&idx| pool[idx].candidate.text.as_str())
                .collect();
            let scores = self.score_p2c_candidates(keys, mode, &texts);
            for (idx, score) in missing_indices.into_iter().zip(scores) {
                pool[idx].p2c_score = score;
            }
        }

        /// P2C log-prob 与章句三元 log-prob 的联合重排权重（跨场景整句评测消融锁定）。
        const FUSION_LM_ALPHA: f64 = 0.60;
        let min_p2c = pool
            .iter()
            .filter_map(|item| item.p2c_score)
            .fold(f64::INFINITY, f64::min);
        let fallback_p2c = if min_p2c.is_finite() {
            min_p2c - 3.0
        } else {
            -20.0
        };

        let personal = self.personal();
        let mut scored: Vec<(f64, usize, Candidate)> = pool
            .into_iter()
            .enumerate()
            .map(|(orig_idx, item)| {
                let p2c = item.p2c_score.unwrap_or(fallback_p2c);
                let (lm, personal_delta) = sentence::score_text_trigram_personal(
                    &item.candidate.text,
                    &*self.language_model,
                    Some(personal),
                    |w| self.learner.weight(w),
                )
                .unwrap_or((-18.5 * item.candidate.text.chars().count() as f64, 0.0));
                let len_penalty = if item.candidate.text.chars().count() != target_len {
                    -2.5
                } else {
                    0.0
                };
                let joint = p2c + FUSION_LM_ALPHA * lm + personal_delta + len_penalty;
                (joint, orig_idx, item.candidate)
            })
            .collect();

        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        head.into_iter()
            .chain(scored.into_iter().map(|(_, _, c)| c))
            .collect()
    }

    /// 整句按哪种切分转：切分器只按结构排序（音节少、完整的在前），打平时靠贪心，`shangou` 排在前面的是 `shang ou`。
    /// 打平的几种（音节数与不完整音节数都与第一种相同）各转一遍，取路径分最高的，分数相同时留排在前面的。
    pub(in crate::engine) fn sentence_segmentation<'s>(
        &self,
        segmentations: &'s [Segmentation],
        typos: bool,
    ) -> Option<&'s Segmentation> {
        self.sentence_segmentation_with_best(segmentations, typos)
            .map(|(best, _)| best)
    }

    /// 同 [`Self::sentence_segmentation`]，并带回选切分时顺手算出的 `convert_sentence(best, typos)` 结果：
    /// 只有一种打平切分、且首选没用模糊音补充音节时直接跳过转换（返回 `None`），否则把胜出那条的转换结果留给下游复用。
    pub(in crate::engine) fn sentence_segmentation_with_best<'s>(
        &self,
        segmentations: &'s [Segmentation],
        typos: bool,
    ) -> Option<(&'s Segmentation, Option<Option<Conversion>>)> {
        let first = segmentations.first()?;
        let tied = |s: &&Segmentation| {
            s.syllables.len() == first.syllables.len()
                && s.incomplete_count() == first.incomplete_count()
        };
        // 首选切分用了模糊音补充音节时，模糊补充更少、完整度相同的切分也要比分，不能只看打平的那几种
        let first_fuzzy = first.fuzzy_count();
        if first_fuzzy == 0 && segmentations.iter().take_while(tied).take(2).count() == 1 {
            return Some((first, None));
        }
        let mut best_score = f64::NEG_INFINITY;
        let mut best_seg = first;
        let mut best_conversion: Option<Conversion> = None;
        let mut consider = |segmentation: &'s Segmentation| {
            let conversion = self.convert_sentence(&segmentation.patterns(), typos);
            let score = conversion
                .as_ref()
                .filter(|conversion| !conversion.has_placeholder())
                .map_or(f64::NEG_INFINITY, |conversion| conversion.score);
            if score > best_score {
                best_score = score;
                best_seg = segmentation;
                best_conversion = conversion;
            }
        };
        for segmentation in segmentations
            .iter()
            .take_while(tied)
            .take(TIED_SEGMENTATIONS)
        {
            consider(segmentation);
        }
        if first_fuzzy > 0 {
            for segmentation in segmentations
                .iter()
                .skip_while(tied)
                .filter(|s| {
                    s.incomplete_count() == first.incomplete_count()
                        && s.fuzzy_count() < first_fuzzy
                })
                .take(TIED_SEGMENTATIONS)
            {
                consider(segmentation);
            }
        }
        Some((best_seg, Some(best_conversion)))
    }

    /// 整段拼音的整句候选：最优切分至少两个音节、且最优路径不止一个词时才有（空格上屏的就是它）。
    /// 整段本身就是词库里的词时不重复；有音节没转成字的不算句子。
    /// 词级候选里已有同文本同读音的候选时不出（那条留在词级排序给它的位置），同文本不同读音的从 `items` 里去掉。
    ///
    /// `alternates` 为真且输入够长时把重排后的第 2、3 条路径也给出来（[`SENTENCE_CANDIDATES`] 条封顶）：
    /// 长句错一个字就得整句拆开重打，一条候选不够用；短输入不给，那几格留给词级候选更值。
    /// 备选只收真整句（路径上不止一个词），「整段读成一个词」那种噪声信道的判断只认第一条。
    ///
    /// 敲的拼音每个音节都完整（[`reads_as_typed`]）、原样读出的最优路径又全是认识的词（[`Self::credible`]）时只按原样读：
    /// 敲错边读出的最优路径与原样不同就当第二条给（`shabi` 原样 沙比 / 傻逼，杀不 排第二；`meiganxi` 原样 美感洗，没关系 排第二），
    /// 要不要把它提到第一交给带前文的选词模型去比。原样读不通（有残缺音节，或只读得出 咋嫩 这种碎片）时敲错边照旧可以赢（`zanen` → 咱们）。
    pub(in crate::engine) fn plain_sentence(
        &self,
        items: &mut Vec<Candidate>,
        best: &Segmentation,
        typos: bool,
        alternates: bool,
        precomputed_typos: Option<Option<Conversion>>,
    ) -> Vec<Candidate> {
        if best.syllables.len() < 2 {
            return Vec::new();
        }
        let patterns = best.patterns();
        // 末尾只敲了一个声母（viterbi 放行的落单声母，见 #619）时，词级已有一个整词逐音节对上
        // 全部输入（`houxuank` → 候选框、`zaiw` → 在外），整句把同一个声母猜成另一句话
        // （后悬空、在我）就不该插到那个词前面：与「整段本就是词库词时不出整句」同一道理。
        let trailing_single_initial =
            best.last_is_partial() && best.syllables.last().is_some_and(|s| s.text.len() == 1);
        if trailing_single_initial
            && items.iter().any(|c| {
                c.kind == CandidateKind::Chinese
                    && c.syllables.len() == patterns.len()
                    && c.syllables
                        .iter()
                        .zip(&patterns)
                        .all(|(syllable, pattern)| pattern.accepts(syllable))
            })
        {
            return Vec::new();
        }
        let wanted = if alternates && best.syllables.len() >= ALTERNATE_MIN_SYLLABLES {
            if self.has_choice_model() {
                CHOICE_SENTENCE_CANDIDATES
            } else {
                SENTENCE_CANDIDATES
            }
        } else {
            1
        };
        let abbr_lattice = self.is_ambiguous_abbreviated(best);
        let mut precomputed_as_typed: Option<Vec<Conversion>> = None;
        let mut precomputed_typo_paths: Option<Vec<Conversion>> = None;
        let (as_typed, corrected) = if typos && reads_as_typed(best) {
            let raw_corrected = match precomputed_typos {
                Some(conversion) => conversion,
                None => self
                    .sentence_paths(&patterns, true, false, 1)
                    .into_iter()
                    .next(),
            };
            let altered = raw_corrected
                .as_ref()
                .is_some_and(|path| path.altered() && !path.has_placeholder());
            let as_typed_paths = if !abbr_lattice {
                let paths = self.sentence_paths(&patterns, false, false, wanted);
                let ok = paths.first().is_some_and(|path| {
                    self.credible(path, altered.then_some(raw_corrected.as_ref()).flatten())
                });
                precomputed_as_typed = Some(paths);
                ok
            } else {
                self.sentence_paths(&patterns, false, false, 1)
                    .first()
                    .is_some_and(|path| {
                        self.credible(path, altered.then_some(raw_corrected.as_ref()).flatten())
                    })
            };
            let corrected = if as_typed_paths && altered {
                raw_corrected
            } else {
                if !as_typed_paths && wanted == 1 && !abbr_lattice && !self.reranks_paths() {
                    precomputed_typo_paths = Some(raw_corrected.into_iter().collect());
                }
                None
            };
            (as_typed_paths, corrected)
        } else {
            if !abbr_lattice
                && wanted == 1
                && !self.reranks_paths()
                && let Some(conversion) = precomputed_typos
            {
                if typos {
                    precomputed_typo_paths = Some(conversion.into_iter().collect());
                } else {
                    precomputed_as_typed = Some(conversion.into_iter().collect());
                }
            }
            (false, None)
        };
        let mut out = self.sentence_candidates_with(
            items,
            best,
            &patterns,
            typos && !as_typed,
            wanted,
            precomputed_as_typed,
            precomputed_typo_paths,
        );
        let Some(corrected) = corrected else {
            return out;
        };
        if items
            .iter()
            .chain(out.iter())
            .any(|c| c.text == corrected.text)
        {
            return out;
        }
        self.corrected_alternates
            .borrow_mut()
            .push(corrected.text.clone());
        let candidate = Candidate {
            kind: if corrected.word_count() >= 2 {
                CandidateKind::Sentence
            } else {
                CandidateKind::Chinese
            },
            text: corrected.text,
            syllables: corrected.syllables,
            reading: None,
            translation: None,
            aux_code: None,
        };
        // 原样那条撞上词级候选、整句一条都不出时，备选跟在词级首选后面
        if out.is_empty() {
            let position = (leading_english(items) + 1).min(items.len());
            items.insert(position, candidate);
        } else {
            out.insert(1, candidate);
            out.truncate(wanted.max(2));
        }
        out
    }

    /// 英文尾胜出时（词级只查了头段，未查整段），若 `plain_sentence` 因整段最优路径是主词库单整词
    /// 而返回空，这里按原样音节取回该单整词作为第 2 位拼音兜底候选（若头段补全已将其沉在后面则一并去重）。
    fn plain_word_fallback(
        &self,
        items: &mut Vec<Candidate>,
        full: &Segmentation,
    ) -> Option<Candidate> {
        let conversion = self
            .sentence_paths(&full.patterns(), false, false, 1)
            .into_iter()
            .next()?;
        if conversion.has_placeholder()
            || conversion.word_count() != 1
            || conversion.syllables.len() != full.syllables.len()
        {
            return None;
        }
        if let Some(index) = items.iter().position(|c| c.text == conversion.text) {
            items.remove(index);
        }
        Some(Candidate {
            text: conversion.text,
            kind: CandidateKind::Chinese,
            syllables: conversion.syllables,
            reading: None,
            translation: None,
            aux_code: None,
        })
    }

    /// 原样读出的路径上，纠正那条没有的词语言模型都认识（没接模型时退回主词库里的词都算），且至少有一个多字词：这样才算「读得通」。
    /// 只看有没有词等于从不纠：青简词库里几乎每种读音都有个词（赞恩、咋嫩），它们模型不认识；
    /// 每个音节也总有个常用字，全靠单字拼出来的（赞 + 恩）不算。
    /// 不要求主词库：补充词库里模型认识的词（傻逼）也是用户敲的原话。
    /// 两条都有的词不算：长句里有个模型不认识的专名（菩提伽耶），纠正那条也照样带着它，不能因此判原样读不通（`xintaan…` → 新法案）。
    fn credible(&self, path: &Conversion, corrected: Option<&Conversion>) -> bool {
        let shared = |text: &str| corrected.is_some_and(|c| c.words.iter().any(|w| w.text == text));
        !path.has_placeholder()
            && path.words.iter().any(|word| word.text.chars().count() >= 2)
            && path
                .words
                .iter()
                .filter(|word| !shared(&word.text))
                .all(|word| {
                    if self.language_model.is_empty() {
                        self.in_primary_dictionary(&word.text, &word.syllables)
                    } else {
                        self.language_model.log_prob(None, &word.text).is_some()
                    }
                })
    }

    /// [`Self::plain_sentence`] 里按一种读法（`typos` 决定加不加敲错边）出的整句候选。
    pub(super) fn sentence_candidates(
        &self,
        items: &mut Vec<Candidate>,
        best: &Segmentation,
        typos: bool,
        wanted: usize,
    ) -> Vec<Candidate> {
        let patterns = best.patterns();
        self.sentence_candidates_with(items, best, &patterns, typos, wanted, None, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn sentence_candidates_with(
        &self,
        items: &mut Vec<Candidate>,
        best: &Segmentation,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
        typos: bool,
        wanted: usize,
        mut precomputed_as_typed: Option<Vec<Conversion>>,
        precomputed_typos: Option<Vec<Conversion>>,
    ) -> Vec<Candidate> {
        let abbr_lattice = self.is_ambiguous_abbreviated(best);
        let mut paths = if abbr_lattice {
            self.abbreviated_lattice_paths(best, wanted)
        } else if !typos {
            precomputed_as_typed
                .take()
                .unwrap_or_else(|| self.sentence_paths(patterns, false, false, wanted))
        } else {
            precomputed_typos.unwrap_or_else(|| self.sentence_paths(patterns, true, false, wanted))
        };
        if paths.is_empty() {
            return Vec::new();
        }
        // 不按原样读的路径（敲错边 / 模糊音）不许压过「敲的拼音本身就是一个词」：`jineng` 按 `jin eng` 切时
        // 词图里没有 技能，敲错边读出 近藤；`ceshi` 读出 的是。词级候选里有音节正好拼成整段输入的词时退回原样的路径。
        // 只认语言模型认识的主词库词（没接模型时认全部主词库词），以及用户在这串键下明确选过的词或用户自造词：
        // 青简词库里几乎每种读音都有个冷门词（`zanen` 的 赞恩 / 咋嫩、`jiusi` 的 就死），算上它们敲错就再也纠不回
        // 咱们 / 就是；但用户选过或自造的精确词（如 `nailong` 的 奶龙）不能反过来被敲错词压住。
        if !abbr_lattice && paths[0].altered() {
            let letters = best.joined("");
            let spelled_exactly = items.iter().any(|c| {
                c.kind == CandidateKind::Chinese
                    && c.syllables.concat() == letters
                    && (self.learner.choice_weight(&letters, &c.text) > 0
                        || self.is_user_word(c)
                        || (self.in_primary_dictionary(&c.text, &c.syllables)
                            && (self.language_model.is_empty()
                                || self.language_model.log_prob(None, &c.text).is_some())))
            });
            if spelled_exactly {
                paths = precomputed_as_typed
                    .take()
                    .unwrap_or_else(|| self.sentence_paths(patterns, false, false, wanted));
            }
        }
        let mut out: Vec<Candidate> = Vec::new();
        for (rank, conversion) in paths.into_iter().enumerate() {
            if out.len() >= wanted {
                break;
            }
            // 最优路径不合格就一条都不出：它不合格多半是「整段本来就是一个词」（`nihao` → 你好），
            // 这时越过它去拿第二条路径，等于把 你号 插到词库词 你好 前面
            let first = rank == 0;
            if conversion.has_placeholder() {
                if first {
                    return Vec::new();
                }
                continue;
            }
            // 半打混拼（如 `bzhida` 差最后一字母 `o`）：词级按末音节真前缀已命中主词库整词（不知道），
            // 而整句把末音节锁死成完整音节只能拼出得分更低的碎片（北至 + 大）时，不抢到整词前面
            if first
                && !conversion.altered()
                && conversion.word_count() >= 2
                && self.prefix_extended_word_beats_sentence(items, best, conversion.score)
            {
                return Vec::new();
            }
            // 整段本来就是一个词时不出整句；但路径靠敲错变体把整段读成的一个词（`meiganxi` → 没关系）是噪声信道的判断，
            // 词级查询按原样查不到它，作为普通词候选插到最前。只读了一部分（末尾没打完的音节没算进去）的不插。
            // 备选只收真整句，单个词的第 2、3 条路径是噪声
            // 补充词库的整词（只用、可到）在词级排序里低一档，排在 智永 这种主词库生僻词后面；
            // 词图拿语言模型比过它和拆开的读法，它是最优就照样插到最前
            let whole_secondary = first
                && conversion.word_count() == 1
                && (abbr_lattice || conversion.syllables.len() == best.syllables.len())
                && !self.in_primary_dictionary(&conversion.text, &conversion.syllables);
            let kind = if conversion.word_count() >= 2 {
                CandidateKind::Sentence
            } else if first
                && (conversion.altered() || whole_secondary)
                && (abbr_lattice || conversion.syllables.len() == best.syllables.len())
            {
                CandidateKind::Chinese
            } else if first {
                return Vec::new();
            } else {
                continue;
            };
            if out.iter().any(|c| c.text == conversion.text) {
                continue;
            }
            // 词级候选里已经有同样的文本：读音也相同就是同一个候选，不重复插、词留在词级排序给它的位置
            //（先是 / 有的 这种整句恰好拼成一个词的，词级排序更可信）；读音不同的是按别的读音对上的词
            //（云端学来的错读音用户词 `我的 wo di` 靠敲错变体对上 `wode`），那条不是这个候选，去掉它，整句以正确读音顶上
            // 撞上的是补充词库的词就不算：它在词级排序里低一档，留着它等于把词图选的首选压到后面去
            if let Some(index) = items.iter().position(|c| c.text == conversion.text) {
                if items[index].syllables == conversion.syllables
                    && self.in_primary_dictionary(&items[index].text, &items[index].syllables)
                {
                    // 首选与词级候选撞上：整句这边一条都不出（备选插在它前面会绕到那条词前面去）
                    if first {
                        return Vec::new();
                    }
                    continue;
                }
                items.remove(index);
            }
            out.push(Candidate {
                text: conversion.text,
                kind,
                syllables: conversion.syllables,
                reading: None,
                translation: None,
                aux_code: None,
            });
        }
        out
    }

    /// 跑一次整句转换：主词库 + 用户词（含模糊音与敲错写法，命中的按代价扣分），静态语言模型与个人 n-gram 插值，用户选择次数加分。
    /// `typos` 为假时不加敲错边。
    pub(in crate::engine) fn convert_sentence(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
        typos: bool,
    ) -> Option<Conversion> {
        self.convert_sentence_with(patterns, typos, false)
    }

    /// 同 [`Self::convert_sentence`]，`whole` 为真时末尾单字母也读（[`sentence::convert_whole`]），只给比分用。
    /// 接了神经重打分器时取前 [`RESCORE_PATHS`] 条路径，按「路径分 + λ·(神经分 − 静态分)」重排（[`Self::rescore_paths`]）：
    /// 神经分替换的是静态二元模型那部分判断，个人 n-gram 插值、用户加分、敲错代价原样保留。
    /// 返回重排后的第一条；`score` 始终是静态尺度的路径分，神经分不写进去，跨读法的比较才还成立。
    pub(in crate::engine) fn convert_sentence_with(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
        typos: bool,
        whole: bool,
    ) -> Option<Conversion> {
        self.sentence_paths(patterns, typos, whole, 1)
            .into_iter()
            .next()
    }

    /// 注音每个音节敲的声调：`patterns` 就是当前输入解出来的那串音节（或其开头一段）时才给，
    /// 纠错、英文尾段等换过切分的给空，免得声调错位到别的音节上。
    fn sentence_tones(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
    ) -> Vec<Option<u8>> {
        let Some(decoded) = self.decode(self.composition.scope()) else {
            return Vec::new();
        };
        let Some(segmentation) = decoded.segmentation() else {
            return Vec::new();
        };
        let aligned = patterns.len() <= segmentation.syllables.len()
            && patterns
                .iter()
                .zip(&segmentation.syllables)
                .all(|(pattern, syllable)| pattern.text == syllable.text);
        if aligned { decoded.tones() } else { Vec::new() }
    }

    /// 重排后的整句路径，最好的在前。`want` 是调用方要几条：只要一条时没接模型就只算一条
    /// （拼写纠错对每个候选都要转一次，多算几条纯是浪费）；要备选时至少算这么多条。
    pub(in crate::engine) fn sentence_paths(
        &self,
        patterns: &[qingjian_dictionary::SyllablePattern<'_>],
        typos: bool,
        whole: bool,
        want: usize,
    ) -> Vec<Conversion> {
        let dictionaries = self.all_dictionaries();
        let expanded = self.expand_positions(patterns, typos);
        let k = if self.reranks_paths() {
            RESCORE_PATHS.max(want)
        } else {
            want
        };
        let table = self.char_table(patterns);
        let emission = |start: usize, text: &str, syllables: &[String]| {
            table.as_deref().map_or(0.0, |table| {
                char_emission(table, patterns, start, text, syllables)
            })
        };
        let tones = self.sentence_tones(patterns);
        let input = sentence::SearchInput::new(
            &dictionaries,
            &*self.language_model,
            self.personal(),
            |text| self.learner.weight(text),
            |index, syllable| expanded.cost(index, syllable),
        )
        .with_tones(&tones)
        .with_emission(&emission)
        .with_limits(self.search_limits);
        let mut paths = sentence::convert_paths(
            &input,
            &expanded.positions(),
            whole,
            k,
            &mut self.span_cache.borrow_mut(),
        );
        // 与最优路径差得太远的不参与：那种差距多半是个人 n-gram 拉开的
        if paths.len() > 1 {
            let floor = paths[0].score - self.neural_margin;
            paths.retain(|p| p.score >= floor);
            // 条件是这批路径共同解释的那段按键，不是整个作用域：英文尾巴那条只转换了 head，
            // 拿整段当条件会让它凭空背上没覆盖的字母
            let keys: String = patterns.iter().map(|p| p.text).collect();
            self.rescore_paths(&mut paths, &keys);
        }
        paths
    }

    /// 含 `zh` / `ch` / `sh` 双字母声母歧义的长全拼纯简拼（≥ 4 键，如 `wxqsh`、`jtqsh`、`jtsmsh`）：
    /// 改走字节偏移音节 DAG，让双字母声母与拆成两个单字母声母的所有组合在一次 Viterbi 里竞争。
    pub(in crate::engine) fn is_ambiguous_abbreviated(&self, best: &Segmentation) -> bool {
        self.shuangpin.is_none()
            && !self.zhuyin
            && best.letters() >= MIN_ABBR_LATTICE_LETTERS
            && best.syllables.len() >= 2
            && best.syllables.iter().all(|s| !s.complete)
            && best
                .syllables
                .iter()
                .any(|s| matches!(s.text.as_str(), "zh" | "ch" | "sh"))
    }

    /// 在字节偏移 DAG 上做含 `zh/ch/sh` 歧义的纯简拼整句转换：每个双字母声母位同时挂
    /// 「跨 2 顶点的双声母边（带 [`DIGRAPH_INITIAL_PENALTY`]）」与「两段跨 1 顶点的单声母边」。
    pub(in crate::engine) fn abbreviated_lattice_paths(
        &self,
        best: &Segmentation,
        want: usize,
    ) -> Vec<Conversion> {
        // 先算顶点总数：双字母声母占 2 格，其余音节占 1 格
        let total_vertices: usize = best
            .syllables
            .iter()
            .map(|s| {
                if matches!(s.text.as_str(), "zh" | "ch" | "sh") {
                    2
                } else {
                    1
                }
            })
            .sum();
        let mut graph: Vec<Vec<sentence::LatticeEdge<'_>>> =
            (0..total_vertices).map(|_| Vec::new()).collect();
        // 每条边对应的模糊音展开模式单独存，再借给 `LatticeEdge`
        let mut expanded_storage: Vec<(usize, usize, f64, crate::fuzzy::Expanded)> = Vec::new();
        let mut pos = 0;
        for syllable in &best.syllables {
            let text = syllable.text.as_str();
            if matches!(text, "zh" | "ch" | "sh") {
                let first = &text[..1];
                let second = &text[1..];
                expanded_storage.push((
                    pos,
                    pos + 2,
                    DIGRAPH_INITIAL_PENALTY,
                    self.fuzzy
                        .expand(&[qingjian_dictionary::SyllablePattern::prefix(text)]),
                ));
                expanded_storage.push((
                    pos,
                    pos + 1,
                    0.0,
                    self.fuzzy
                        .expand(&[qingjian_dictionary::SyllablePattern::prefix(first)]),
                ));
                expanded_storage.push((
                    pos + 1,
                    pos + 2,
                    0.0,
                    self.fuzzy
                        .expand(&[qingjian_dictionary::SyllablePattern::prefix(second)]),
                ));
                pos += 2;
            } else {
                expanded_storage.push((
                    pos,
                    pos + 1,
                    0.0,
                    self.fuzzy.expand(&[syllable.pattern()]),
                ));
                pos += 1;
            }
        }
        for (from, to, penalty, expanded) in &expanded_storage {
            if let Some(patterns) = expanded.positions().into_iter().next() {
                graph[*from].push(sentence::LatticeEdge {
                    to: *to,
                    patterns,
                    penalty: *penalty,
                    aux: None,
                });
            }
        }
        let dictionaries = self.all_dictionaries();
        let input = sentence::SearchInput::new(
            &dictionaries,
            &*self.language_model,
            self.personal(),
            |text| self.learner.weight(text),
            |_, _| 0.0,
        )
        .with_limits(self.search_limits);
        let beam = self.search_limits.beam_width;
        let mut paths = sentence::convert_lattice_paths(
            &input,
            &graph,
            beam,
            want,
            &mut self.span_cache.borrow_mut(),
        );
        // `DIGRAPH_INITIAL_PENALTY` 是跨音节数长度均衡偏置，不是敲错代价，不把原样简拼路径标成 altered
        for path in &mut paths {
            path.penalty = 0.0;
        }
        paths
    }

    /// 含简拼的半打混拼（如 `bzhida` 差最后一字母 `o`）：末音节本身完整但还是更长音节的真前缀
    /// （`da` → `dao`），词级候选里是否已有主词库整词靠末音节真扩展逐音节覆盖全部输入且得分高于整句碎片。
    fn prefix_extended_word_beats_sentence(
        &self,
        items: &[Candidate],
        best: &Segmentation,
        sentence_score: f64,
    ) -> bool {
        if reads_as_typed(best) {
            return false;
        }
        let Some(last) = best.syllables.last() else {
            return false;
        };
        if !last.complete || !parser::is_syllable_prefix(&last.text) {
            return false;
        }
        let mut patterns = best.patterns();
        let count = patterns.len();
        patterns[count - 1].complete = false;
        let log_total = (self.total_frequency() as f64).max(1.0).ln();
        items.iter().any(|c| {
            if c.kind != CandidateKind::Chinese
                || c.syllables.len() != count
                || c.syllables[count - 1].len() <= last.text.len()
                || !c
                    .syllables
                    .iter()
                    .zip(&patterns)
                    .all(|(syllable, pattern)| pattern.accepts(syllable))
            {
                return false;
            }
            let exact: Vec<_> = c
                .syllables
                .iter()
                .map(|s| qingjian_dictionary::SyllablePattern::complete(s))
                .collect();
            let Some(hit) = self
                .all_dictionaries()
                .into_iter()
                .filter(|d| !d.is_secondary())
                .find_map(|d| {
                    d.lookup_exact(&exact)
                        .into_iter()
                        .find(|m| m.text == c.text)
                })
            else {
                return false;
            };
            let word_score = self.word_log_prob(&hit, log_total)
                + crate::ranking::path_weight_bonus(self.learner.weight(&c.text), count);
            word_score > sentence_score
        })
    }

    /// 整句与生成整句列表内部按选择记忆提拔：若靠后的整句或生成整句比首位选得更多
    /// （三字及以上多 1 次即胜出，两字需选满 [`CHOSEN_TWO_CHAR_WORD_MIN_CHOICES`] 次），
    /// 取选择次数最高的一条挪到首位（平手保留原序）。
    fn promote_chosen_sentence(
        &self,
        ordered: &mut Vec<Candidate>,
        choice_of: &impl Fn(&str) -> u32,
    ) {
        let Some(lead) = ordered.first() else {
            return;
        };
        let lead_choice = choice_of(&lead.text);
        let lead_user_word = lead.kind == CandidateKind::Chinese && self.is_user_word(lead);
        let mut best_index: Option<usize> = None;
        let mut best_choice = lead_choice;
        for (index, candidate) in ordered.iter().enumerate().skip(1) {
            if !matches!(
                candidate.kind,
                CandidateKind::Sentence | CandidateKind::Generated
            ) {
                continue;
            }
            let chosen = choice_of(&candidate.text);
            let chars = candidate.text.chars().count();
            let eligible = if chars >= crate::engine::choice::CHOSEN_WORD_MIN_CHARS {
                chosen > lead_choice
            } else {
                chars == 2 && chosen >= CHOSEN_TWO_CHAR_WORD_MIN_CHOICES && chosen > lead_choice
            };
            if eligible && (!lead_user_word || chosen > lead_choice) && chosen > best_choice {
                best_choice = chosen;
                best_index = Some(index);
            }
        }
        if let Some(index) = best_index {
            let winner = ordered.remove(index);
            ordered.insert(0, winner);
        }
    }

    /// 词级首选（已确认覆盖整段输入）是否应留在本地整句前面：
    /// 用户词只要选次不低于整句即优先；三字及以上词库词选得比整句多即优先；
    /// 两字词库词至少选满 [`CHOSEN_TWO_CHAR_WORD_MIN_CHOICES`] 次且多于整句时优先。
    pub(super) fn chosen_word_beats_sentence(
        &self,
        candidate: &Candidate,
        chosen: u32,
        lead_choice: u32,
    ) -> bool {
        if candidate.kind != CandidateKind::Chinese {
            return false;
        }
        if self.is_user_word(candidate) {
            return chosen >= lead_choice;
        }
        let chars = candidate.text.chars().count();
        if chars >= crate::engine::choice::CHOSEN_WORD_MIN_CHARS {
            chosen > lead_choice
        } else {
            chars == 2 && chosen >= CHOSEN_TWO_CHAR_WORD_MIN_CHOICES && chosen > lead_choice
        }
    }
}

/// 选词模型重排完只留前 [`SENTENCE_CANDIDATES`] 条整句：词图交给模型的 [`CHOICE_SENTENCE_CANDIDATES`] 条多半只差一两个字，
/// 全显示会把第一页的词挤走。没被模型排到前面的那些本来就只是给它比的。
pub(in crate::engine) fn trim_sentence_alternates(items: &mut Vec<Candidate>) {
    let mut kept = 0;
    items.retain(|c| {
        if c.kind != CandidateKind::Sentence {
            return true;
        }
        kept += 1;
        kept <= SENTENCE_CANDIDATES
    });
}
