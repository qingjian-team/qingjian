//! 「拼音头 + 英文尾」的中英混输：`woxiangxuehaorust` → 我想学好rust，切分、与整段拼音读法比分、拼出整句。

use crate::engine::query::english_mix::{
    boundary_crossed_partial_penalty, english_log_prob, plain_abbreviation_penalty,
};
use crate::engine::{
    ENGLISH_SWITCH_PENALTY, Learner, MIN_COMPLETION_LETTERS, MIN_ENGLISH_TAIL_HEAD_LETTERS,
    MIN_ENGLISH_TAIL_LETTERS, MIN_PINYIN_LIKE_TAIL_LETTERS,
};
use crate::sentence::Conversion;
use crate::{Candidate, CandidateKind, Engine, Segmentation, correction, parser};

/// 「拼音头 + 英文尾」的切法：`woxiangxuehaorust` 切成头 `woxiangxuehao` 与尾 rust。
/// 见 [`Engine::split_english_tail`]。
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EnglishTail {
    /// 头段（拼音）占作用域开头多少字节。
    pub head_len: usize,

    /// 尾段对应的英文词，按词表里的写法（`api` → API）。
    pub word: String,

    /// 整段字母也能读成拼音（`database` → da ta ba se，`woxiangxuehaorust` → … ru s… t… 简拼）：两种读法要比分，
    /// 见 [`Engine::mixed_beats_plain`]；整段根本切不成拼音的（`wodeid` 的 i、`woyongvim` 的 v）直接按英文读。
    pub competes: bool,

    /// 全拼下可与整段纠错比分：至少四个字母，或为随包词表里的全大写缩写。
    competes_with_correction: bool,

    /// 这个英文词的 log 概率（按词表词频估），比分用。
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
        let (competes, unlikely) = if let Some(layout) = shuangpin {
            let full_decoded = layout.decode_fuzzy(scope, &self.fuzzy);
            let full_complete = full_decoded.is_complete() && !full_decoded.pinyin().is_empty();
            let mixed_complete = self.shuangpin_full_pinyin && self.is_fully_segmentable(scope);
            let complete = full_complete || mixed_complete;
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
            let acronym = word.bytes().any(|b| b.is_ascii_uppercase());
            let known = personal.is_some_and(|words| words.get(tail).is_some());
            if len == MIN_ENGLISH_TAIL_LETTERS && !acronym && !known {
                return None;
            }
            let tail_is_pinyin = match shuangpin {
                Some(layout) => layout.decode_fuzzy(tail, &self.fuzzy).is_complete(),
                None => parser::is_fully_segmentable(tail),
            };
            // 双拼的尾段能完整解成双拼就不切：4 个键已是两个完整音节（`male` = ma le、`make` = ma ke），
            // 不像全拼 4 个字母常常只够一个音节
            if tail_is_pinyin && (shuangpin.is_some() || len < MIN_PINYIN_LIKE_TAIL_LETTERS) {
                return None;
            }
            let head = &scope[..head_len];
            let head_valid = match shuangpin {
                Some(layout) => {
                    let decoded = layout.decode_fuzzy(head, &self.fuzzy);
                    (decoded.is_complete() && !decoded.pinyin().is_empty())
                        || (self.shuangpin_full_pinyin && self.is_fully_segmentable(head))
                }
                None => self.is_fully_segmentable(head),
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
            // 短词是否有资格比分只看随包词表的原始大小写，个人表仅影响能否认作英文尾。
            let bundled = self.english.as_ref();
            Some(EnglishTail {
                head_len,
                word: word.to_owned(),
                competes,
                competes_with_correction: long_tail
                    || bundled
                        .and_then(|words| words.get(tail))
                        .is_some_and(|word| word.bytes().all(|b| b.is_ascii_uppercase())),
                // 词频只问随包表：个人表存的是使用次数，当 Zipf×1000 读会一律塌到兜底值
                //（`English` 用过 2 次 → Zipf 0.002 → 兜底 3.0，真实 5.19，白丢 5 nat），
                // 等于一个英文词用过一次就更难打出来。个人表里独有的词（`kubectl`）本来就走兜底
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
        let best = self.sentence_segmentation(segmentations, true)?;
        Some((
            best,
            self.convert_sentence_static_guarded(best, true, whole)?,
        ))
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
        let score = head.static_score - head.penalty + tail.log_prob - ENGLISH_SWITCH_PENALTY;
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
    /// 直接按拼音读，不再让英文尾段（`long` → 那long）把整段截断。
    pub(in crate::engine::query) fn mixed_beats_plain(
        &self,
        scope: &str,
        tail: &EnglishTail,
    ) -> bool {
        let Some(plain_segmentations) = self.segment_for_english_tail(scope) else {
            return false;
        };
        if self.has_chosen_plain_word(scope, &plain_segmentations) {
            return false;
        }
        let (Some((head, mixed)), Some((plain_segmentation, plain))) = (
            self.mixed_tail_score(scope, tail),
            self.tail_conversion(&plain_segmentations, true),
        ) else {
            return false;
        };
        let mut abbr_penalty =
            plain_abbreviation_penalty(plain_segmentation, scope.len() - tail.head_len);
        if abbr_penalty == 0.0 && self.shuangpin.is_none() && tail.competes_with_correction {
            abbr_penalty = boundary_crossed_partial_penalty(plain_segmentation, tail.head_len);
        }
        let plain_score = plain.static_score - plain.penalty - abbr_penalty;
        tracing::debug!(
            word = %tail.word,
            head = %head.text, head = head.static_score - head.penalty,
            plain = %plain.text, plain = plain_score, abbr_penalty,
            tail_log_prob = tail.log_prob, mixed,
            wins = mixed > plain_score,
            "mixed vs plain score"
        );
        mixed > plain_score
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
        let mut syllables = conversion.syllables;
        syllables.push(typed.to_owned());
        Some(Candidate {
            text: format!("{}{}", conversion.text, tail.word),
            kind: CandidateKind::Sentence,
            syllables,
            reading: None,
            translation: None,
            aux_code: None,
        })
    }
}
