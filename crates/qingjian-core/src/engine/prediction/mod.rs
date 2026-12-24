//! 联想：候选之外的异步补充。
//!
//! [`Predictor`] 由壳注入（网络实现在 `qingjian-predict`，Core 永远不联网），Engine 负责裁剪上下文、
//! 编号请求、校验云端词的拼音、丢弃过期结果。联想**不参与排序、不阻塞输入**；
//! 云端词到了只补进候选窗口第一页末尾几格（[`crate::CandidateLayout`]），前面的本地候选不挪。
//!
//! Engine 这一侧的实现：组句中发请求、收结果校验、Tab 接受整句；翻译选中文字也走这里。

mod cloud_word;
mod fuzzy;
mod kind;
mod pending;
mod policy;
mod predictor;
mod question;
mod reading;
mod request;
mod response;
mod script;
mod surrounding_text;

pub use cloud_word::CloudWord;
use fuzzy::{mismatch_count, tolerance};
pub use kind::PredictionKind;
pub use policy::PredictionPolicy;
pub use predictor::{NoPredictor, Predictor};
pub use question::restates_question;
pub use request::PredictionRequest;
pub use response::Prediction;
pub use script::translation_target;
pub use surrounding_text::SurroundingText;

use super::{
    Engine, Learner, MIN_PREDICTION_LETTERS, PREDICTION_CANDIDATE_HINTS, SENTENCE_WORD_MAX_CHARS,
    query,
};
use crate::candidate::Candidate;
use crate::engine::commit::LastCommit;
use crate::engine::input_log::{InputLogEntry, InputLogger, InputSource};
use crate::engine::keys::{is_raw, segment_longest_prefix, take_first_chars, take_last_chars};
use crate::parser::{self, Segmentation};
use crate::{sentence, shortcut};

pub(crate) use pending::PendingPrediction;

/// 反查一个词的读音时最多试多少种逐字音节组合：多音字多的词组合会爆，超了就放弃回灌。
const MAX_READING_COMBINATIONS: usize = 256;

impl Engine {
    /// 是否接了会联想的 Predictor；壳据此决定要不要起轮询定时器、画云朵标识。
    pub fn prediction_enabled(&self) -> bool {
        self.predictor.is_enabled()
    }

    /// 显式选区翻译是否可用；单独接入本地翻译不会打开云联想。
    pub fn translation_enabled(&self) -> bool {
        self.translation_predictor.as_ref().map_or_else(
            || self.predictor.is_enabled(),
            |provider| provider.is_enabled(),
        )
    }

    pub fn prediction_policy(&self) -> PredictionPolicy {
        self.predictor.policy()
    }

    /// 发一次联想请求，返回序号；没接 Predictor、私密输入中或拼音太短时不发，返回 `None`。
    ///
    /// 要的是「当前作用域拼音对应的词」和整句补全；`candidates` 是本地候选，只取前几个当提示。
    /// `surrounding` 是应用给的光标前后文本，在这里按观察窗口裁剪，壳给得再多也只发这么多；
    /// 应用给不出上下文就只靠拼音，本地输入历史不可靠、不用。上屏之后不联想：没有拼音约束的下文联想只是噪音。
    pub fn request_prediction(
        &mut self,
        surrounding: Option<SurroundingText>,
        candidates: &[Candidate],
    ) -> Option<u64> {
        if !self.predictor.policy().automatic {
            self.cancel_prediction();
            return None;
        }
        self.submit_prediction(surrounding, candidates, false)
    }

    /// 显式按需联想，跳过停键等待；保留旧入口的自动等待行为。
    pub fn request_manual_prediction(
        &mut self,
        surrounding: Option<SurroundingText>,
        candidates: &[Candidate],
    ) -> Option<u64> {
        self.submit_prediction(surrounding, candidates, true)
    }

    fn submit_prediction(
        &mut self,
        surrounding: Option<SurroundingText>,
        candidates: &[Candidate],
        manual: bool,
    ) -> Option<u64> {
        if !self.predictor.is_enabled() || self.private {
            return None;
        }
        // 不发也要换序号：正在飞的旧结果对应的是上一个输入状态，回来了也不能显示
        self.prediction_sequence += 1;
        // 新一轮组句作废旧组句联想；翻译不依赖拼音，允许它继续返回。
        self.pending_predictions
            .retain(|_, pending| is_translation(pending.kind));
        // 辅码态在按码筛词，云端词没有码、进来只会打乱；不发请求，槽位自然收起
        if self.aux_filter().is_some() {
            return None;
        }
        let policy = self.predictor.policy();
        let (before, after) = match surrounding {
            Some(text) => (
                take_last_chars(&text.before, policy.before),
                take_first_chars(&text.after, policy.after),
            ),
            None => (String::new(), String::new()),
        };
        let scope = self.composition.scope();
        // 九宫格敲的是数字：问云端用这次查询的拼音行，没查过这段就不发
        let nine_key_pinyin = if self.nine_key {
            let snapshot = self.last_query.borrow();
            let snapshot = snapshot.as_ref().filter(|s| s.scope == scope)?;
            Some(snapshot.pinyin.clone())
        } else {
            None
        };
        if self.english_mode
            || self.stroke
            || self.modes().is_expression(scope, self.zhuyin)
            || (nine_key_pinyin.is_none()
                && is_raw(
                    scope,
                    self.modes(),
                    self.shuangpin.as_deref(),
                    self.zhuyin,
                    &self.fuzzy,
                    self.direct_aux_active().then_some(self.aux_gather_key),
                ))
        {
            return None;
        }
        // 问字模式：问题本身就是全部上下文，不带应用文本、不要整句、本地没有候选可提示
        let question = self.modes().is_question(scope, self.zhuyin);
        // 不需要云端词或整句补全时不发空的组句请求；候选翻译单独请求。
        if !question && policy.slots == 0 && !policy.sentence {
            return None;
        }
        if question
            && (shortcut::unicode_form(self.modes().question_body(scope, self.zhuyin)).is_some()
                || self.english_word_candidate(scope).is_some())
        {
            // 码点输入本地出字符、整段是英文词本地出词，都不问云端
            return None;
        }
        let (kind, pinyin_source, before, after) = if question {
            (
                PredictionKind::Question,
                self.modes().question_body(scope, self.zhuyin),
                String::new(),
                String::new(),
            )
        } else {
            (
                PredictionKind::Compose,
                nine_key_pinyin.as_deref().unwrap_or(scope),
                before,
                after,
            )
        };
        // 双拼：问云端用的是解出来的全拼，不是敲的键；开了全拼混输时取最优读法，避免把全拼输入按双拼残读
        let decoded = self.best_decoded(pinyin_source);
        let pinyin_source: &str = decoded.as_ref().map_or(pinyin_source, |d| d.pinyin());
        let letters = pinyin_source.chars().filter(|c| *c != '\'').count();
        if letters < MIN_PREDICTION_LETTERS {
            return None;
        }
        let (pinyin, syllables, guess, abbreviated) =
            match self.segment_longest_prefix(pinyin_source) {
                Ok((segmentations, tail)) => {
                    let best = segmentations.first();
                    (
                        query::join_marked(&segmentations, tail),
                        best.map_or(0, |s| s.syllables.len()),
                        self.local_guess(&segmentations),
                        best.is_some_and(mostly_abbreviated),
                    )
                }
                Err(_) => (pinyin_source.to_owned(), 0, String::new(), false),
            };
        let request = PredictionRequest {
            sequence: self.prediction_sequence,
            manual,
            kind,
            before,
            after,
            pinyin,
            letters: pinyin_source.replace('\'', ""),
            syllables,
            // 通讯录里的名字不发给云端
            candidates: candidates
                .iter()
                .filter(|c| !self.is_private_name(&c.text))
                .take(PREDICTION_CANDIDATE_HINTS)
                .map(|c| c.text.clone())
                .collect(),
            guess: if self.mentions_contact(&guess) {
                String::new()
            } else {
                guess.clone()
            },
            // 简拼（半数以上音节是缩写）不问词：模型按声母凑出来的大多是生造词（复合语气、符号映射），
            // 只问整句补全；问字模式的答案不受这条限制（答案本来就对不上问题的拼音）。
            max_items: if abbreviated && !question {
                0
            } else {
                policy.max_items
            },
            want_sentence: policy.sentence && !question,
            text: String::new(),
            source_language: String::new(),
            target_language: String::new(),
        };
        self.pending_predictions.insert(
            self.prediction_sequence,
            PendingPrediction {
                kind,
                scope: scope.to_owned(),
                question_guess: if question { guess } else { String::new() },
            },
        );
        self.predictor.submit(request);
        Some(self.prediction_sequence)
    }

    /// 把应用里选中的一段文字交给翻译提供方（壳里快捷键触发）：主要是汉字就译成学习语言，是外文（拉丁字母、假名）就译成中文
    /// （`translation_target`）。提供方不可用、私密输入中、文字为空时不发，返回 `None`；
    /// 译文从 [`Self::poll_prediction`] 的 `sentence` 里出。不进学习、不动缓冲区。
    pub fn request_translation(&mut self, text: &str) -> Option<u64> {
        self.submit_translation_kind(text, true, PredictionKind::Translate, None, None)
    }

    /// 指定语言对（`source` ⇄ `target`）发起翻译（不依赖学习语言设置）。
    /// 提供方不可用、私密输入中、文字为空或两端语种相同时返回 `None`。
    pub fn request_translation_between(
        &mut self,
        text: &str,
        source: crate::Language,
        target: crate::Language,
    ) -> Option<u64> {
        if source == target {
            return None;
        }
        self.submit_translation_kind(
            text,
            true,
            PredictionKind::Translate,
            Some(source),
            Some(target),
        )
    }

    /// 为候选词按当前学习语言重新生成一条译文。结果在 `sentence` 字段返回。
    pub fn request_candidate_translation(&mut self, text: &str) -> Option<u64> {
        let restored = self.traditional.restore(text);
        self.submit_translation_kind(
            restored.as_deref().unwrap_or(text),
            true,
            PredictionKind::CandidateTranslation,
            None,
            None,
        )
    }

    /// 为平台自有候选请求指定语言的译文（例如越南语候选固定译成中文）。
    pub fn request_candidate_translation_to(
        &mut self,
        text: &str,
        language: crate::Language,
    ) -> Option<u64> {
        let text = text.trim();
        if !self.predictor.is_enabled() || self.private || text.is_empty() {
            return None;
        }
        self.prediction_sequence += 1;
        let sequence = self.prediction_sequence;
        self.pending_predictions
            .retain(|_, pending| !is_translation(pending.kind));
        self.pending_predictions.insert(
            sequence,
            PendingPrediction {
                kind: PredictionKind::CandidateTranslation,
                scope: String::new(),
                question_guess: String::new(),
            },
        );
        self.predictor.submit(PredictionRequest {
            sequence,
            manual: true,
            kind: PredictionKind::CandidateTranslation,
            before: String::new(),
            after: String::new(),
            pinyin: String::new(),
            letters: String::new(),
            syllables: 0,
            candidates: Vec::new(),
            guess: String::new(),
            max_items: 1,
            want_sentence: true,
            text: text.to_owned(),
            source_language: String::new(),
            target_language: language.code().to_owned(),
        });
        Some(sequence)
    }

    /// 面板翻译组：目标语言由用户选定（外文原文已在框里换成中文），与「翻译选中文字」走同一个提供方。
    pub(crate) fn submit_panel_translation(
        &mut self,
        text: &str,
        language: crate::Language,
    ) -> Option<u64> {
        self.submit_translation_kind(text, true, PredictionKind::Translate, None, Some(language))
    }

    /// `target` 为 `None` 时按学习语言定：候选译文就是学习语言，其余按原文是不是外文换（`translation_target`）。
    fn submit_translation_kind(
        &mut self,
        text: &str,
        manual: bool,
        kind: PredictionKind,
        source: Option<crate::Language>,
        target: Option<crate::Language>,
    ) -> Option<u64> {
        let candidate = kind == PredictionKind::CandidateTranslation;
        let text = if manual && !candidate {
            text
        } else {
            text.trim()
        };
        let learning = self.translator.language();
        let native = manual && !candidate && self.translation_predictor.is_some();
        let enabled = if native {
            self.translation_enabled()
        } else {
            self.predictor.is_enabled()
        };
        if !enabled
            || self.private
            || text.trim().is_empty()
            || (candidate && learning == crate::Language::Chinese)
        {
            return None;
        }
        self.prediction_sequence += 1;
        let request = PredictionRequest {
            sequence: self.prediction_sequence,
            manual,
            kind,
            before: String::new(),
            after: String::new(),
            pinyin: String::new(),
            letters: String::new(),
            syllables: 0,
            candidates: Vec::new(),
            guess: String::new(),
            max_items: 1,
            want_sentence: true,
            text: text.to_owned(),
            source_language: source.map_or_else(String::new, |language| language.code().to_owned()),
            target_language: match target {
                Some(language) => language.code(),
                None if kind == PredictionKind::CandidateTranslation => learning.code(),
                None => translation_target(text, learning).code(),
            }
            .to_owned(),
        };
        // 普通翻译只保留最新一条；用户明确触发的候选译文独立等待，不能被自动整句译文覆盖。
        self.pending_predictions.retain(|_, pending| {
            if kind == PredictionKind::CandidateTranslation {
                !is_translation(pending.kind)
            } else {
                pending.kind != PredictionKind::Translate
            }
        });
        self.pending_predictions.insert(
            self.prediction_sequence,
            PendingPrediction {
                kind,
                scope: String::new(),
                question_guess: String::new(),
            },
        );
        if native {
            if let Some(provider) = self.translation_predictor.as_mut() {
                provider.submit(request);
            }
        } else {
            self.predictor.submit(request);
        }
        Some(self.prediction_sequence)
    }

    /// 作废正在飞的联想（用户清空了拼音、关掉了联想框）。
    pub fn cancel_prediction(&mut self) {
        self.prediction_sequence += 1;
        self.predictor.cancel();
        if let Some(provider) = self.translation_predictor.as_mut() {
            provider.cancel();
        }
        self.pending_predictions.clear();
    }

    /// 作废组句联想，保留当前整句候选翻译；候选文本没有变化时壳无需重新请求翻译。
    pub fn cancel_composition_prediction(&mut self) {
        self.prediction_sequence += 1;
        self.pending_predictions
            .retain(|_, pending| is_translation(pending.kind));
    }

    /// 作废在等的文字翻译（翻译选中文字、移动端的翻译框）；清空或关掉翻译框时调。
    pub fn cancel_sentence_translation(&mut self) {
        self.pending_predictions
            .retain(|_, pending| pending.kind != PredictionKind::Translate);
    }

    /// 候选译文等待超时：只作废这一条，不影响当前组句联想和整句译文。
    pub fn cancel_candidate_translation(&mut self, sequence: u64) {
        self.pending_predictions.remove(&sequence);
    }

    /// 取回最近一次请求的结果；过期结果直接丢。没有就绪的结果返回 `None`，不阻塞。
    /// 结果可能是空的（模型没给出可用条目），壳据此停止等待。
    pub fn poll_prediction(&mut self) -> Option<Prediction> {
        while let Some(mut prediction) = self
            .translation_predictor
            .as_mut()
            .and_then(|provider| provider.poll())
            .or_else(|| self.predictor.poll())
        {
            if let Some(pending) = self.pending_predictions.remove(&prediction.sequence) {
                if self.answer_panel_translation(prediction.sequence, &prediction.sentence) {
                    continue;
                }
                // 屏蔽词与云联想删除表对非翻译类云端返回一律生效（issue #1331）
                if !is_translation(pending.kind) {
                    let suppressed = |text: &str| {
                        self.blocked.iter().any(|word| text.contains(word.as_str()))
                            || self.learner.is_cloud_blocked(text)
                    };
                    prediction.words.retain(|word| !suppressed(&word.text));
                    if prediction.sentence.as_deref().is_some_and(suppressed) {
                        prediction.sentence = None;
                    }
                }
                // 问字的答案、翻译的译文和敲的拼音本来就对不上，只有组句联想的云端词要校验
                if pending.kind == PredictionKind::Question {
                    let guess = &pending.question_guess;
                    prediction
                        .words
                        .retain(|word| !restates_question(&word.text, guess));
                } else if pending.kind == PredictionKind::Compose && !self.question_mode() {
                    if self.predictor.policy().slots == 0 {
                        // 用户不要云端词，只留整句补全
                        prediction.words.clear();
                    } else {
                        self.validate_cloud_words(&mut prediction.words);
                    }
                    if !prediction.is_empty() {
                        // 给过用户什么：紧接着的上屏说明接没接受（本地联想能不能替代云端的尺子）
                        self.logger.record(InputLogEntry::Prediction {
                            scope: pending.scope,
                            words: prediction.words.iter().map(|w| w.text.clone()).collect(),
                            sentence: prediction.sentence.clone(),
                        });
                    }
                }
                // 云端词与整句不走候选列表，赶不上 query 那边的 apply，这里单独转并记还原表。
                // 释义那一类不转：它出来的是中文释义，简繁在挂到候选上时才处理
                if !is_translation(pending.kind) {
                    for word in &mut prediction.words {
                        word.text = self.traditional.convert_remember(&word.text);
                    }
                    if let Some(sentence) = &mut prediction.sentence {
                        *sentence = self.traditional.convert_remember(sentence);
                    }
                }
                return Some(prediction);
            }
            tracing::debug!(
                sequence = prediction.sequence,
                current = self.prediction_sequence,
                "丢弃过期的联想结果"
            );
        }
        None
    }

    /// 只留下拼音对得上的云端词：汉字逐字配拼音，英文逐词配原文，拼音与输入的编辑距离在容许范围内
    /// （简拼不算错，允许少量错字 / 漏字 / 多字，纠错就靠这个）。模型偶尔会给出根本不是这个拼音的词，这些不进候选。
    pub(super) fn validate_cloud_words(&self, words: &mut Vec<CloudWord>) {
        let decoded = self.best_decoded(self.composition.scope());
        let typed = decoded
            .as_ref()
            .map_or(self.composition.scope(), |d| d.pinyin());
        let letters = typed.chars().filter(|c| *c != '\'').count();
        words.retain(|word| {
            let fits = reading::align(&word.text, &word.syllables).is_some_and(|readings| {
                let literal_len = readings.iter().map(|reading| match reading {
                    reading::Reading::Literal(text) => text.len(),
                    reading::Reading::Pinyin(_) => 0,
                }).sum();
                letters.checked_sub(literal_len).is_some_and(|pinyin_letters| {
                    mismatch_count(typed, readings) <= tolerance(pinyin_letters)
                })
            });
            if !fits {
                tracing::debug!(text = %word.text, syllables = ?word.syllables, "Dropped cloud word with mismatched reading");
            }
            fits
        });
    }

    /// 用户接受一条整句补全：作用域内的拼音作废、句子上屏。句子没有拼音，记不了词频，
    /// 但按语言模型把它切成词（[`sentence::segment_text`]）逐条记进个人 n-gram，与选整句候选一样；
    /// 标点处断句，句尾是标点时之后的词按句首记。整句退格删光再重打时这些转移一并退回。
    /// 切出的词逐词反查词库能对齐读音、且整句满足本地整句同样的回灌条件时（单句、几个多字词拼成、
    /// 总字数不超限，issue #604），以整句读音为键走 `finish_buffer` 学成用户词，
    /// 记进这次上屏的 `phrase`，退格撤销时一并退回；对不齐就只记 n-gram。
    pub fn accept_prediction(&mut self, text: &str) -> String {
        self.chain.clear_code_words();
        // 壳送回来的是繁体那份：先换回简体，下面的学习、日志、n-gram 一律看简体
        let traditional_text = text.to_owned();
        let restored = self.traditional.restore(text);
        let text = restored.as_deref().unwrap_or(text);
        let (_, input) = self.whole_scope();
        self.apply_retraction(&input, "", text, &[]);
        self.recording.clear();
        let keys = self.composition.scope().to_owned();
        let log_id = self.log_commit(&keys, text, InputSource::CloudSentence);
        self.meter_commit(text, InputSource::CloudSentence, false);
        self.translate_for_encounter(text);
        self.composition.drain_scope();
        self.punctuation.note_committed(text);
        self.note_text(text);
        let mut phrase = None;
        match sentence::segment_text(text, &*self.language_model) {
            Some(clauses) => {
                let buffer_left = !self.composition.is_empty();
                let count = clauses.len();
                // 回灌要整句读音当学习键：云端补全只敲了开头，敲的拼音对不齐整句，
                // 读音只能逐词反查词库（见 [`Self::sentence_readings`]）；多句不合成
                let readings = if !buffer_left && count == 1 {
                    self.sentence_readings(&clauses[0])
                } else {
                    None
                };
                if let Some(readings) = &readings
                    && !self.chain.same_buffer()
                {
                    let key: String = readings.iter().flatten().cloned().collect();
                    self.chain.begin_buffer(key);
                }
                for (clause_index, words) in clauses.iter().enumerate() {
                    // 第一句接着前面上屏的词；标点之后的各句从句首起
                    if clause_index > 0 {
                        self.chain.reset();
                    }
                    for (word_index, word) in words.iter().enumerate() {
                        let syllables: &[String] = match &readings {
                            Some(readings) => &readings[word_index],
                            None => &[],
                        };
                        self.record_word(
                            word,
                            syllables,
                            1,
                            false,
                            buffer_left || clause_index + 1 < count,
                        );
                    }
                }
                if readings.is_some() {
                    phrase = self.finish_buffer(SENTENCE_WORD_MAX_CHARS);
                }
                if text.chars().last().is_some_and(|c| !c.is_alphanumeric()) {
                    self.chain.reset();
                }
                tracing::debug!(clauses = count, "整句补全已记入个人 n-gram");
            }
            None => self.chain.reset(),
        }
        let commit = LastCommit {
            text: text.to_owned(),
            chars: traditional_text.chars().count(),
            tail: traditional_text.chars().last(),
            english_tail: crate::spacing::trailing_spaced_word(&traditional_text)
                .map(str::to_owned),
            input,
            syllables: Vec::new(),
            chosen: None,
            choice: None,
            transitions: std::mem::take(&mut self.recording),
            typos: Vec::new(),
            erased: 0,
            log_id,
            phrase,
            skipped_penalty: None,
        };
        self.remember_commit(commit);
        self.take_held() + &traditional_text
    }

    /// 云端整句回灌成用户词需要的读音：与本地整句同一组条件（至少两个词、每个词不止一个字、
    /// 总字数不超过 [`SENTENCE_WORD_MAX_CHARS`]），切出的词逐词反查词库，整句都对得上才返回。
    fn sentence_readings(&self, words: &[String]) -> Option<Vec<Vec<String>>> {
        let chars: usize = words.iter().map(|w| w.chars().count()).sum();
        if words.len() < 2
            || chars > SENTENCE_WORD_MAX_CHARS
            || words.iter().any(|w| w.chars().count() < 2)
        {
            return None;
        }
        words.iter().map(|w| self.word_reading(w)).collect()
    }

    /// 一个词在词库里的读音：逐字列出词库认的音节再组合验证，组合起来词库里有这个词才算数，
    /// 多音字靠词级命中定读音。组合数太多就放弃，宁可不学也不学错读音。
    fn word_reading(&self, word: &str) -> Option<Vec<String>> {
        let chars: Vec<char> = word.chars().collect();
        if chars.is_empty() {
            return None;
        }
        let mut per_char: Vec<Vec<&str>> = Vec::with_capacity(chars.len());
        let mut combinations: usize = 1;
        for ch in &chars {
            let ch = ch.to_string();
            let readings: Vec<&str> = parser::SYLLABLES
                .iter()
                .copied()
                .filter(|syllable| self.char_reads(&ch, syllable))
                .collect();
            if readings.is_empty() {
                return None;
            }
            combinations = combinations.checked_mul(readings.len())?;
            if combinations > MAX_READING_COMBINATIONS {
                return None;
            }
            per_char.push(readings);
        }
        let mut indices = vec![0usize; chars.len()];
        loop {
            let combo: Vec<String> = per_char
                .iter()
                .zip(&indices)
                .map(|(options, &index)| options[index].to_owned())
                .collect();
            let refs: Vec<&str> = combo.iter().map(String::as_str).collect();
            let attested = self.all_dictionaries().into_iter().any(|dictionary| {
                dictionary
                    .lookup(&refs, false)
                    .iter()
                    .any(|hit| hit.exact && hit.text == word)
            });
            if attested {
                return Some(combo);
            }
            let mut position = indices.len();
            loop {
                if position == 0 {
                    return None;
                }
                position -= 1;
                indices[position] += 1;
                if indices[position] < per_char[position].len() {
                    break;
                }
                indices[position] = 0;
            }
        }
    }

    /// 云端词学成用户词时用哪套音节。模型给的读音偶有错（我的 → wo di），错读音学进去以后只会按错读音出来，
    /// 还会把整句候选里正确的同文本词顶掉；用户敲的拼音能切成与字数相同的完整音节、每个又是对应字的读音时以敲的为准，
    /// 否则仍用模型的，但模型的读音里有词库不认「这个字读这个音」的就不学。
    pub(super) fn learned_syllables(&self, candidate: &Candidate) -> Option<Vec<String>> {
        if !candidate.text.chars().all(script::is_han) {
            return None;
        }
        let chars: Vec<String> = candidate.text.chars().map(String::from).collect();
        let decoded = self.best_decoded(self.composition.scope());
        let typed = decoded
            .as_ref()
            .map_or(self.composition.scope(), |d| d.pinyin());
        if let Ok((segmentations, "")) = segment_longest_prefix(typed)
            && let Some(best) = segmentations.first()
            && best.syllables.len() == chars.len()
            && best
                .syllables
                .iter()
                .zip(&chars)
                .all(|(s, c)| s.complete && self.accepts_reading(c, &s.text))
        {
            return Some(best.syllables.iter().map(|s| s.text.clone()).collect());
        }
        let fits = candidate.syllables.len() == chars.len()
            && candidate
                .syllables
                .iter()
                .zip(&chars)
                .all(|(s, c)| self.accepts_reading(c, s));
        fits.then(|| candidate.syllables.clone())
    }

    /// 这个字按这个读音能不能接受：词库里这个字有这个读音；词库根本不认识这个字（生僻字）时没法核对，照单全收。
    fn accepts_reading(&self, ch: &str, syllable: &str) -> bool {
        self.char_reads(ch, syllable) || !parser::SYLLABLES.iter().any(|s| self.char_reads(ch, s))
    }

    /// 词库（含用户词）里这个字有没有这个读音。
    fn char_reads(&self, ch: &str, syllable: &str) -> bool {
        let pattern = [qingjian_dictionary::SyllablePattern {
            text: syllable,
            complete: true,
        }];
        self.all_dictionaries()
            .into_iter()
            .any(|d| d.lookup_exact(&pattern).iter().any(|hit| hit.text == ch))
    }
}

fn is_translation(kind: PredictionKind) -> bool {
    matches!(
        kind,
        PredictionKind::Translate | PredictionKind::CandidateTranslation
    )
}

/// 半数以上音节是缩写（声母 `f` 或未打完的前缀 `zho`）：这种输入下模型按声母凑词基本只会给生造词，
/// 只问整句补全。`fhyq` → 符合要求 是缩写，`fuheyaoqiu` 不是，`nih`（两全一缩）也不是。
fn mostly_abbreviated(segmentation: &Segmentation) -> bool {
    let total = segmentation.syllables.len();
    total > 0
        && segmentation
            .syllables
            .iter()
            .filter(|syllable| !syllable.complete)
            .count()
            * 2
            >= total
}
