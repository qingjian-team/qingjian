//! 「拼音头 + 英文尾」的中英混输：`woxiangxuehaorust` → 我想学好rust，切分、与整段拼音读法比分、拼出整句。

use crate::engine::keys::matches_patterns;
use crate::engine::query::english_mix::{
    english_log_prob, is_known_acronym, is_two_letter_acronym, personal_english_bonus,
    plain_partial_omission_penalty,
};
use crate::engine::{
    ENGLISH_SWITCH_PENALTY, Learner, MIN_COMPLETION_LETTERS, MIN_ENGLISH_TAIL_HEAD_LETTERS,
    MIN_ENGLISH_TAIL_LETTERS, MIN_PINYIN_LIKE_TAIL_LETTERS, STATIC_ALTERNATE_SCORE_MARGIN,
};
use crate::english::adapt_mixed_case;
use crate::sentence::Conversion;
use crate::{Candidate, CandidateKind, Engine, Segmentation, correction, parser};

/// 混输句单音节头段在主词库里取多少个同音字来匹配用户历史选择：
/// 覆盖单音节高频同音字（如 `duan` 的 段/短/端/断），同时把单次查询的扫描开销封顶在常量级。
const MIXED_HEAD_SINGLE_SYLLABLE_LIMIT: usize = 16;

/// 混输句多音节头段取前几条整句路径来匹配用户历史选择：
/// 与常规整句备选规模同阶，足够覆盖常见同音头段且避免多路径搜索拖慢按键。
const MIXED_HEAD_SENTENCE_PATHS: usize = 4;

/// 比输后仍将混输整句兜底插到前排所需的个人英文词最少使用次数：
/// 挡住只原样上屏过 1 次的残缺拼音或偶发词，反复使用过的个人英文词才享有前排兜底，
/// 比分里的 `personal_bonus` 加分规则不变。
const PERSONAL_ENGLISH_FALLBACK_MIN_USES: u32 = 2;

/// 比输后允许前排兜底的最大静态分差（nat），复用与普通备选整句同源的 [`STATIC_ALTERNATE_SCORE_MARGIN`]（4.5）：
/// 真实惜败混输（如 `duanhash`、`duancache`、`qingcache`、`xiedemo`）落差在 0.1～4.0 nat 内，
/// 而硬劈完整中文词的惨败（如 `youpan → 哟upan`、`diannao → 第annao`、`xianzai → 西anzai`）落差在 11+ nat，
/// 即使个人表里用过多次也不硬塞进前排。
const PERSONAL_ENGLISH_FALLBACK_MAX_GAP: f64 = STATIC_ALTERNATE_SCORE_MARGIN;

/// 句末英文混输与整段拼音读法比分的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::engine::query) enum MixedTailVerdict {
    /// 混输胜出，整句按「拼音头 + 英文尾」生成。
    Wins,
    /// 混输惜败（落差不超过 [`PERSONAL_ENGLISH_FALLBACK_MAX_GAP`] 且未选过纯中文整词），
    /// 若英文尾满足个人兜底条件可补一条次选。
    CloseLoss,
    /// 混输惨败或用户已选过纯中文整词，整段按拼音读且不再强塞混输兜底。
    ClearLoss,
}

/// 「拼音头 + 英文尾」的切法：`woxiangxuehaorust` 切成头 `woxiangxuehao` 与尾 rust。
/// 见 [`Engine::split_english_tail`]。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EnglishTail {
    /// 头段（拼音）占作用域开头多少字节。
    pub head_len: usize,

    /// 尾段对应的英文词，按词表里的写法（`api` → API）。
    pub word: String,

    /// 整段字母也能读成拼音（`database` → da ta ba se，`woxiangxuehaorust` → … ru s… t… 简拼）：两种读法要比分，
    /// 见 [`Engine::compare_mixed_tail`]；整段根本切不成拼音的（`wodeid` 的 i、`woyongvim` 的 v）直接按英文读。
    pub competes: bool,

    /// 全拼下可与整段纠错比分：至少四个字母，或为随包词表里的全大写缩写。
    pub(in crate::engine) competes_with_correction: bool,

    /// 比输后是否允许兜底塞到前排：需已收入个人英文词表、非完整拼音（或为已知缩写），
    /// 且个人使用次数达到 [`PERSONAL_ENGLISH_FALLBACK_MIN_USES`]。
    pub(in crate::engine) personal_fallback: bool,

    /// 个人英文词表（`user_english`）里的使用次数加成（nat），比分时叠在 `log_prob` 上。
    pub(in crate::engine) personal_bonus: f64,

    /// 这个英文词的静态 log 概率（按随包词表词频估），比分用。
    pub log_prob: f64,
}

impl Engine {
    /// 整段输入的末尾是不是一个英文词：`woxiangxuehaorust` → 我想学好 + rust（双拼同样支持：`woderust` → 我的 + rust）。
    ///
    /// 尾段要在英文词表里（个人表或随包表），头段要能切成每个音节都完整的拼音（双拼下为完整双拼音节）。
    /// 尾段自己就是完整拼音的（`database`、`fan`）在全拼下要至少 [`MIN_PINYIN_LIKE_TAIL_LETTERS`] 个字母；
    /// 两个字母的尾段只认缩写词（ID / TV / OK）和个人表里的词：`to` / `it` 这类太容易撞上简拼。
    /// 同时满足的取最长的尾段（`wodedatabase` 取 database 不取 base）。注音、带 `'` 的输入不切；
    /// 整段本身是英文词（`agent`）、纠错胜出（`shiide` → 是的）或有英文补全（`releas` → release）的也不切，
    /// 那几条路本来就排第一。
    /// 切出来只说明「可以这么读」，与拼音读法谁排前面看 `competes` 与比分。
    ///
    /// 关掉「打拼音时也给英文词」（`english_in_chinese = false`）时整条路都停：英文词不再作为句尾参与分词，
    /// `nanine` 回到 `na ni ne` 的拼音读法，`kaifarust` 不再出 开发rust（#766）。
    pub(crate) fn split_english_tail(&self, scope: &str) -> Option<EnglishTail> {
        let tail = self.exact_english_tail(scope)?;
        if self.shuangpin.is_none() && self.active_correction(scope).is_some() {
            return None;
        }
        Some(tail)
    }

    fn exact_english_tail(&self, scope: &str) -> Option<EnglishTail> {
        if !self.english_in_chinese
            || self.zhuyin
            || scope.len() < MIN_ENGLISH_TAIL_HEAD_LETTERS + MIN_ENGLISH_TAIL_LETTERS
        {
            return None;
        }
        let shuangpin = self.shuangpin.as_deref();
        let valid_chars = match shuangpin {
            Some(layout) => scope.chars().all(|c| layout.is_key(c)),
            None => scope.bytes().all(|b| b.is_ascii_lowercase()),
        };
        if !valid_chars {
            return None;
        }
        let lists = self.english_lists();
        if lists.is_empty() {
            return None;
        }
        // 整段是随包表里的英文词（`agent`）：那条路本来就排第一，不切。
        // 个人表不算：打不出来时原样上屏会把整串失败的拼音（`woxiangxuexirust`）学成「英文词」，
        // 再拿它把混输这条路堵掉就是死循环——越打不出来学得越多，越学越打不出来
        if self
            .english
            .as_ref()
            .is_some_and(|words| words.get(scope).is_some())
        {
            return None;
        }
        let (competes, unlikely) = if shuangpin.is_some() {
            let complete = self.shuangpin_mixed_is_complete(scope);
            (complete, !complete)
        } else {
            let full = self.segment(scope).ok();
            let unlikely = full.is_none()
                || correction::unlikely_pinyin(full.as_ref().and_then(|s| s.first()), "")
                || correction::trailing_single_letter(full.as_ref().and_then(|s| s.first()));
            (full.is_some(), unlikely)
        };
        if unlikely
            && scope.len() >= MIN_COMPLETION_LETTERS
            && lists
                .iter()
                .any(|words| !words.complete(scope, 1).is_empty())
        {
            return None;
        }
        let personal = self.learner.user_english();
        let longest = scope.len() - MIN_ENGLISH_TAIL_HEAD_LETTERS;
        (MIN_ENGLISH_TAIL_LETTERS..=longest).rev().find_map(|len| {
            let head_len = scope.len() - len;
            let tail = &scope[head_len..];
            if !tail.bytes().all(|b| b.is_ascii_lowercase()) {
                return None;
            }
            let words = lists.iter().find(|words| words.get(tail).is_some())?;
            let word = words.get(tail)?;
            let bundled = self.english.as_ref();
            let bundled_word = bundled.and_then(|words| words.get(tail));
            let known_acronym = is_known_acronym(tail, bundled_word);
            let known = personal.is_some_and(|words| words.get(tail).is_some());
            if len == MIN_ENGLISH_TAIL_LETTERS && !is_two_letter_acronym(tail, Some(word)) && !known
            {
                return None;
            }
            let tail_is_shuangpin = shuangpin
                .is_some_and(|layout| layout.decode_fuzzy(tail, &self.fuzzy).is_complete());
            let tail_is_full_pinyin = (shuangpin.is_none() || self.shuangpin_full_pinyin)
                && parser::is_fully_segmentable(tail);
            // 双拼的尾段能完整解成双拼就不切：4 个键已是两个完整音节（`male` = ma le、`make` = ma ke），
            // 不像全拼 4 个字母常常只够一个音节；开启 `shuangpin_full_pinyin` 时，能完整切全拼的短尾段
            // （如 `meiyou` 的 you、`tamen` 的 men、`nameduo` 的 duo）与纯全拼同口径拦掉，
            // ≥4 字母（database / chang / women）或 3 字母全大写缩写（API）放行进入公平比分。
            if tail_is_shuangpin
                || (tail_is_full_pinyin && (len < MIN_PINYIN_LIKE_TAIL_LETTERS && !known_acronym))
            {
                return None;
            }
            let tail_is_pinyin = tail_is_shuangpin || tail_is_full_pinyin;
            let head = &scope[..head_len];
            let head_valid = if shuangpin.is_some() {
                self.shuangpin_mixed_is_complete(head)
            } else {
                self.is_fully_segmentable(head)
            };
            if !head_valid {
                return None;
            }
            let long_tail = len >= MIN_PINYIN_LIKE_TAIL_LETTERS;
            // 双拼很容易在长英文尾里凑出纠错变体（`woderust` → `woderuts`），只让断尾纠错拦短尾。
            if shuangpin.is_some()
                && unlikely
                && !long_tail
                && self.active_correction(scope).is_some()
            {
                return None;
            }
            let personal_uses = personal.and_then(|words| words.frequency(tail));
            // 个人英文词与随包词同等对待：只要不是完整拼音（除非属于已知缩写），即可启用个人加分；
            // 比输后的前排兜底额外要求至少用过 `PERSONAL_ENGLISH_FALLBACK_MIN_USES` 次，
            // 避免只原样上屏过 1 次的偶发词（如 `upan`）在比输后把混输硬塞进前排。
            let personal_eligible = known && (!tail_is_pinyin || known_acronym);
            let personal_fallback = personal_eligible
                && personal_uses.is_some_and(|uses| uses >= PERSONAL_ENGLISH_FALLBACK_MIN_USES);
            Some(EnglishTail {
                head_len,
                word: word.to_owned(),
                competes,
                competes_with_correction: long_tail || known_acronym,
                personal_fallback,
                personal_bonus: if personal_eligible {
                    personal_english_bonus(personal_uses)
                } else {
                    0.0
                },
                // 随包词频（Zipf×1000）单独记在 `log_prob`，个人使用次数单独记在 `personal_bonus`，
                // 避免把个人次数当 Zipf 读塌到兜底值，同时让个人英文词（无论是否在随包表内，如 `hash` / `kubectl`）均获个人加分。
                log_prob: english_log_prob(bundled.and_then(|words| words.frequency(tail))),
            })
        })
    }

    // 混输比分专用：纯静态语言模型转换，不让个人词频或知意字分布把路径拉到静态 OOV 短语节点上。
    fn tail_conversion<'s>(
        &self,
        segmentations: &'s [Segmentation],
        whole: bool,
    ) -> Option<(&'s Segmentation, Conversion)> {
        self.best_static_conversion(segmentations, whole)
    }

    pub(in crate::engine) fn mixed_score_against_correction(&self, scope: &str) -> Option<f64> {
        // 双拼沿用短尾让位规则，避免在切尾时递归查询双拼纠错。
        if self.shuangpin.is_some() {
            return None;
        }
        let tail = self.exact_english_tail(scope)?;
        if !tail.competes_with_correction {
            return None;
        }
        self.mixed_tail_score(scope, &tail).map(|(_, score)| score)
    }

    fn mixed_tail_score(&self, scope: &str, tail: &EnglishTail) -> Option<(Conversion, f64)> {
        let segmentations = self.segment_for_english_tail(&scope[..tail.head_len])?;
        let (_, head) = self.tail_conversion(&segmentations, false)?;
        let score = head.static_score - head.penalty + tail.log_prob + tail.personal_bonus
            - ENGLISH_SWITCH_PENALTY;
        (!head.has_placeholder()).then_some((head, score))
    }

    /// 整段也能读成拼音时两种读法比分：头段整句的得分加英文词的 log 概率、扣掉切到英文的代价，高过整段按拼音读的整句就按英文读。
    /// 拼音读法末尾的单字母也读（`huoz` → 或者，不是 或 + 丢掉 z），两边覆盖同样多的字母才公平。
    /// `wodedatabase`：我的 + database 赢过 我的大塔巴瑟；`womenqubeijing`：我们去北京 赢过 我们去 + Beijing；
    /// `taida`：太大 赢过 他 + Ida；`huoz`：或者 赢过 和 + Oz。
    ///
    /// 两边比的是 `static_score - penalty`（静态语言模型 + 敲错代价），**不含个人 n-gram 与用户加分**：
    /// 头段只覆盖一部分音节，整段读法多出来的那几个音节会白拿一份按长度累积的个人加成。
    /// `woxiangxuexirust` 上实测头段拿 +6.9、整段拿 +21.2，个人模型越肥差距越大——
    /// 用户打得越多混输越打不出来。这是「哪种输入方式」的判断，本来也该由静态模型定，不归个人频次管。
    ///
    /// 例外：用户已经在这串完整键下明确选过中文词、或整段正好是一个用户自造词（例如 `nailong` 选过 奶龙）时，
    /// 直接按拼音读且不补兜底，不再让英文尾段（`long` → 那long）把整段截断。
    pub(in crate::engine::query) fn compare_mixed_tail(
        &self,
        scope: &str,
        tail: &EnglishTail,
    ) -> MixedTailVerdict {
        let Some(plain_segmentations) = self.segment_for_english_tail(scope) else {
            return MixedTailVerdict::ClearLoss;
        };
        if self.has_chosen_mixed_tail(scope, tail) {
            return MixedTailVerdict::Wins;
        }
        if self.has_chosen_plain_word(scope, &plain_segmentations) {
            return MixedTailVerdict::ClearLoss;
        }
        let (Some((head, mixed)), Some((plain_segmentation, plain))) = (
            self.mixed_tail_score(scope, tail),
            self.tail_conversion(&plain_segmentations, true),
        ) else {
            return MixedTailVerdict::ClearLoss;
        };
        let abbr_penalty = if self.shuangpin.is_none() {
            plain_partial_omission_penalty(
                plain_segmentation,
                Some((
                    tail.head_len,
                    scope.len().saturating_sub(tail.head_len),
                    tail.competes_with_correction,
                )),
            )
        } else {
            0.0
        };
        let plain_score = plain.static_score - plain.penalty - abbr_penalty;
        let verdict = if mixed > plain_score {
            MixedTailVerdict::Wins
        } else if plain_score - mixed <= PERSONAL_ENGLISH_FALLBACK_MAX_GAP {
            MixedTailVerdict::CloseLoss
        } else {
            MixedTailVerdict::ClearLoss
        };
        tracing::debug!(
            word = %tail.word,
            head = %head.text, head = head.static_score - head.penalty,
            plain = %plain.text, plain = plain_score, abbr_penalty,
            tail_log_prob = tail.log_prob, mixed,
            ?verdict,
            "mixed vs plain score"
        );
        verdict
    }

    /// 整段完整切分是否命中了用户自造词，或用户在这串完整键下明确选过的词库词。
    pub(super) fn has_chosen_plain_word(
        &self,
        scope: &str,
        segmentations: &[Segmentation],
    ) -> bool {
        let dictionaries = self.all_dictionaries();
        let user_words = self.learner.user_words();
        let choice_scope = self.choice_input_key(scope);
        for segmentation in segmentations {
            if segmentation.incomplete_count() > 0 {
                continue;
            }
            let patterns = segmentation.patterns();
            if user_words.is_some_and(|words| !words.lookup_exact(&patterns).is_empty()) {
                return true;
            }
            if dictionaries.iter().any(|dictionary| {
                dictionary
                    .lookup_exact(&patterns)
                    .iter()
                    .any(|hit| self.learner.choice_weight(&choice_scope, hit.text) > 0)
            }) {
                return true;
            }
        }
        false
    }

    /// 头段拼音转成的汉字加上英文尾段：候选的音节是头段的全拼音节加上敲的尾段字母（上屏按它们消耗拼音）。
    /// 头段有占位音节的不出。
    pub(in crate::engine::query) fn mixed_sentence(
        &self,
        head: &Segmentation,
        tail: &EnglishTail,
        typos: bool,
    ) -> Option<Candidate> {
        let conversion = self.convert_sentence_guarded(head, typos, false)?;
        if conversion.has_placeholder() {
            return None;
        }
        let raw_scope = self.composition.scope();
        let scope = self.wubi_temp_pinyin(raw_scope).unwrap_or(raw_scope);
        let typed = &scope[tail.head_len..];
        let word = if self.shuangpin.is_none()
            && self.composition.has_shifted()
            && self.wubi_temp_pinyin(raw_scope).is_none()
        {
            let typed_scope = self.composition.typed_scope();
            typed_scope.get(tail.head_len..).map_or_else(
                || tail.word.clone(),
                |raw| adapt_mixed_case(&tail.word, raw),
            )
        } else {
            tail.word.clone()
        };
        let mut head_text =
            self.preferred_mixed_head_text(head, &word, &conversion.text, raw_scope);
        let head_patterns = head.patterns();
        let head_clean = head.syllables.len() >= 2
            && !head.last_is_partial()
            && head_text == conversion.text
            && self.learner.weight(&conversion.text) == 0
            && matches_patterns(&conversion.syllables, &head_patterns);
        if head_clean
            && let Some(composed) = self.composed_sentences(&head_patterns)
            && let Some(top) = composed.first()
            && top.chars().count() == head_patterns.len()
        {
            head_text = top.clone();
        }
        let mut syllables = conversion.syllables;
        syllables.push(typed.to_owned());
        Some(Candidate {
            text: format!("{head_text}{word}"),
            kind: CandidateKind::Sentence,
            syllables,
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        })
    }

    /// 用户是否在这串键下明确选过以该英文尾结尾的混输组合（如 `duanhash` 下手选过 `短hash`）：
    /// 命中时直接让混输胜出，对称于 [`Self::has_chosen_plain_word`]。
    fn has_chosen_mixed_tail(&self, scope: &str, tail: &EnglishTail) -> bool {
        let choice_scope = self.choice_input_key(scope);
        if !self.learner.has_choices_for(&choice_scope) {
            return false;
        }
        let Some(head_segs) = self.segment_for_english_tail(&scope[..tail.head_len]) else {
            return false;
        };
        let Some(head) = self.sentence_segmentation(&head_segs, true) else {
            return false;
        };
        self.head_candidates_for_mixed(head)
            .into_iter()
            .any(|head_text| {
                self.learner
                    .choice_weight(&choice_scope, &format!("{head_text}{}", tail.word))
                    > 0
            })
    }

    /// 混输句的头段汉字：默认取整句转换结果；若用户在该串键下明确选过另一条同头段读音的混输组合
    /// （如 `duanhash` 选过 `短hash` 而非默认 `段hash`），或单音节头段用户明显偏好某个字，优先用用户选过的写法。
    fn preferred_mixed_head_text(
        &self,
        head: &Segmentation,
        word: &str,
        default_head: &str,
        raw_scope: &str,
    ) -> String {
        let choice_scope = self.choice_input_key(raw_scope);
        if self.learner.has_choices_for(&choice_scope) {
            let mut best: Option<(u32, String)> = None;
            for candidate_head in self.head_candidates_for_mixed(head) {
                let w = self
                    .learner
                    .choice_weight(&choice_scope, &format!("{candidate_head}{word}"));
                if w > 0 && best.as_ref().is_none_or(|(bw, _)| w > *bw) {
                    best = Some((w, candidate_head));
                }
            }
            if let Some((_, picked)) = best {
                return picked;
            }
        }
        // 头段是单音节（如 `duanhash` 的 `duan`）时，若用户在该音节下有更高选择记忆的字（如选过 `短`），优先用它
        if head.syllables.len() == 1 {
            let head_key = head.joined("");
            if self.learner.has_choices_for(&head_key) {
                let default_choice = self.learner.choice_weight(&head_key, default_head);
                let mut best = (default_choice, default_head.to_owned());
                for candidate_head in self.head_candidates_for_mixed(head) {
                    let w = self.learner.choice_weight(&head_key, &candidate_head);
                    if w > best.0 {
                        best = (w, candidate_head);
                    }
                }
                return best.1;
            }
        }
        default_head.to_owned()
    }

    /// 枚举混输头段的候选汉字（单音节取主词库前 [`MIXED_HEAD_SINGLE_SYLLABLE_LIMIT`] 个同音字，
    /// 多音节取前 [`MIXED_HEAD_SENTENCE_PATHS`] 条整句路径），用于匹配用户历史选择。
    fn head_candidates_for_mixed(&self, head: &Segmentation) -> Vec<String> {
        let patterns = head.patterns();
        let mut out = Vec::new();
        if patterns.len() == 1 {
            for dict in self.all_dictionaries() {
                if dict.is_secondary() {
                    continue;
                }
                for hit in dict
                    .lookup_exact(&patterns)
                    .into_iter()
                    .take(MIXED_HEAD_SINGLE_SYLLABLE_LIMIT)
                {
                    if !out.iter().any(|s| s == hit.text) {
                        out.push(hit.text.to_owned());
                    }
                }
            }
        } else {
            for path in self.sentence_paths(&patterns, false, false, MIXED_HEAD_SENTENCE_PATHS) {
                if !path.has_placeholder() && !out.iter().any(|s| s == &path.text) {
                    out.push(path.text);
                }
            }
        }
        out
    }
}
