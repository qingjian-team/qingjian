//! 上屏：译词标注、按候选消耗缓冲区、对齐音节、学习与撤销、自动造词。

use super::annotation::AnnotationReport;
use super::input_log::{InputLogEntry, InputLogger, InputSource};
use super::learning::Learner;
use super::query::EnglishTail;
use super::{
    ABBREVIATION_CHOICE_PREFIX, AUTO_WORD_MAX_CHARS, AUTO_WORD_THRESHOLD,
    AUTO_WORD_THRESHOLD_SAME_BUFFER, BUFFER_PHRASE_MAX_CHARS, EXPLICIT_TRANSITION_WEIGHT, Engine,
    SENTENCE_WORD_MAX_CHARS, choice_key, reading_key, segment_longest_prefix,
};
use crate::candidate::{Candidate, CandidateKind, CandidateList, Language, Translation};
use crate::correction::edit_distance;
use crate::{parser, sentence};
use qingjian_dictionary::Dictionary;
use std::time::Instant;

mod align;
mod auto_phrase;
mod buffer;
mod chain;
mod last;
mod transition;

pub(super) use chain::CommitChain;
pub use last::LastCommit;
pub(super) use last::{BufferPhrase, Choice};
pub use transition::Transition;

impl Engine {
    /// 给候选补上译文。与 [`Self::query`] 分开调用，平台层可以先画候选再补画译文。
    pub fn annotate(&self, list: &mut CandidateList) -> AnnotationReport {
        let start = Instant::now();
        let mut hits = 0;
        for candidate in &mut list.items {
            // 繁体输出开着时按简体原文查：释义表的键是简体
            let simplified = self.traditional.restore(&candidate.text);
            candidate.translation = self.displayed_translation(
                candidate.kind,
                simplified.as_deref().unwrap_or(&candidate.text),
            );
            hits += usize::from(candidate.translation.is_some());
        }
        AnnotationReport {
            total: list.items.len(),
            hits,
            elapsed: start.elapsed(),
        }
    }

    /// 一条候选在候选窗里显示的那份译文。[`Self::annotate`] 逐条标注、[`Self::commit_recorded`]
    /// 给壳没标过译文的候选补查都走这里，两边查法与后处理完全一样。
    ///
    /// `simplified` 是候选的简体原文：释义表的键是简体，繁体输出开着时调用方先用
    /// `self.traditional.restore` 换回简体再传进来。查到的中文释义（英文候选的中文译词）
    /// 再跟着转成繁体——候选文本已经是繁体了，释义不能还是简体——并补上音标。自定义短语不标译文。
    fn displayed_translation(&self, kind: CandidateKind, simplified: &str) -> Option<Translation> {
        // 学习语言关着（NoTranslator，language == Language::Chinese）时双向都不出译文，
        // 避免把「译文」设为「不显示」后英文候选右侧仍显示中文释义。
        if self.translator.language() == Language::Chinese {
            return None;
        }
        let mut translation = match kind {
            CandidateKind::Custom(_) => None,
            // 英文候选按敲的大小写显示（Company / COMPANY），释义表键是小写
            CandidateKind::English => self.english_translator.translate(simplified).or_else(|| {
                self.english_translator
                    .translate(&simplified.to_ascii_lowercase())
            }),
            _ => self
                .translator
                .translate(simplified)
                .map(|mut translation| {
                    self.mark_fresh(&mut translation);
                    translation
                }),
        }?;
        self.traditional.apply_translation(&mut translation);
        self.annotate_pronunciation(&mut translation);
        Some(translation)
    }

    /// 上屏：记入学习，从缓冲区消耗掉该候选对应的拼音，返回要提交给应用的文本。
    ///
    /// 上屏候选的译文而不是候选本身（壳里修饰键 + 数字）：学习、拼音消耗都和选了这个候选一样，
    /// 返回第 `sense` 条释义的译文（0 是第一条，日文不带注音）。候选没有那么多条释义时不动，返回 `None`。
    /// 译词接在西文词后面时前面补一个空格（`word_space_before`），不看自动空格开没开。
    pub fn commit_translation(&mut self, candidate: &Candidate, sense: usize) -> Option<String> {
        let text = candidate
            .translation
            .as_ref()
            .and_then(|t| t.senses().get(sense))
            .map(|s| s.text.clone())?;
        let lead = self.word_space_before(&text) || self.auto_space_before(&text);
        self.commit_with(candidate, InputSource::Translation, Some(sense));
        // 应用里收到的是译文：退格计数与自动空格的上文都按译文算；补的空格已单独记成一次直通，这里不再算进去
        if let Some(last) = self.recent_commits.last_mut() {
            last.chars = text.chars().count();
            last.tail = text.chars().last();
        }
        let text = if lead { format!(" {text}") } else { text };
        Some(self.take_held() + &text)
    }

    /// 候选比输入短时（`kaifazhe` 选了 开发），剩余拼音留在缓冲区，壳应接着 [`Self::query`]；
    /// 这时选的词先留在组句里、返回空串，整段选完时连同前面留着的一起返回（见 [`Self::take_held`]）。
    /// 候选的最后一个音节比输入长时（`kaif` 选了 开发），把输入吃完。
    /// 开了自动空格（[`Self::set_auto_space`]）时与上文、候选内部的中西文交界都补好空格。
    /// 面板开着时上屏的是面板里的条目：记一次使用（私密输入不记），下次打开排进「常用」。
    pub fn commit(&mut self, candidate: &Candidate) -> String {
        if self.take_panel().is_some() && !self.private && !self.is_contact(&candidate.text) {
            self.panel_history.record(&candidate.text);
        }
        let lead = self.auto_space_before(&candidate.text);
        let before = self.hold_selections.then(|| self.composition.clone());
        let previous_log_id = self.recent_commits.last().map(|commit| commit.log_id);
        let text = self.commit_with(candidate, InputSource::from(candidate.kind), None);
        let learned = self.recent_commits.last().map(|commit| commit.log_id) != previous_log_id;
        let text = if lead { format!(" {text}") } else { text };
        self.hold_or_release(before, text, learned)
    }

    /// [`Self::commit`] 的内部形式：`source` 写进输入日志（上屏译词时不是候选本身），
    /// `used_sense` 是直接打出去的那条译词的序号（词汇记录里算「用过」）。
    pub(super) fn commit_with(
        &mut self,
        candidate: &Candidate,
        source: InputSource,
        used_sense: Option<usize>,
    ) -> String {
        // 上屏了：「上一记退格把组句删空」属于上一段组句，到此作废（issue #932）。
        // 不清的话，删空 → 上屏 → 按住退格，自动重复全被当成「删空后的重复」吞掉，
        // 按住只删得掉一个字（Windows 与安卓上第一下不经过 Core，这个状态更清不掉）。
        self.backspace_emptied = false;
        // 通讯录里的名字只在本机用：上屏照常吃拼音，学习与输入日志这一次都不记
        let mute = !self.private && self.is_contact(&candidate.text);
        if mute {
            self.learner.set_private(true);
            self.logger.set_muted(true);
        }
        let text = self.commit_recorded(candidate, source, used_sense);
        if mute {
            self.learner.set_private(false);
            self.logger.set_muted(false);
        }
        text
    }

    fn commit_recorded(
        &mut self,
        candidate: &Candidate,
        source: InputSource,
        used_sense: Option<usize>,
    ) -> String {
        // 「只上屏某个字」挑出来的这一次（见 `Engine::pick_char`）：取走就清，
        // 免得下一次普通上屏也按挑字处理
        let picked_char = std::mem::take(&mut self.picked_char);
        let picked_syllable = std::mem::take(&mut self.picked_syllable);
        // 繁体输出开着时，壳送回来的是繁体候选：先换回简体，下面的学习、历史、日志一律看简体；
        // 交给应用的仍是 `output` 那份繁体
        let output = candidate.text.clone();
        let restored = self
            .traditional
            .restore(&candidate.text)
            .map(|text| Candidate {
                text,
                ..candidate.clone()
            });
        let candidate = restored.as_ref().unwrap_or(candidate);
        // 整句不是一个词，不记词频；按路径上的词逐条记转移（喂个人 n-gram），路径要在拼音消耗前重算
        let sentence_words = (candidate.kind == CandidateKind::Sentence)
            .then(|| self.sentence_words(candidate))
            .flatten();
        // 下面每条路都可能改学习数据，格子候选的排序跟着变
        self.forget_span_cache();
        // 一段拼音里的第一个词：记下整段的学习键，整段分几次选完时合起来看（见 [`Self::finish_buffer`]）；
        // `split` 表示这次上屏接在同一段拼音里前一次上屏之后
        let split = self.chain.same_buffer();
        if !split {
            let (_, key) = self.whole_scope();
            self.chain.begin_buffer(key);
        }
        let mut typos = Vec::new();
        // 候选的读音键：按输入串记选择时与字面键各记一份（[`Learner::record_choice`]）。
        // 形码 / 英文 / emoji 候选没有音节，自然得到空串。
        // 挑字挑出来的按**它自己的读音**记（取「交易中心」的「易」记成 `yi`），不吃整段前缀；
        // 吃掉多少拼音仍旧按 `syllables`（`pick_char` 里带的是前缀），两件事分开。
        let reading = match &picked_syllable {
            Some(syllable) => reading_key(std::iter::once(syllable.as_str())),
            None => reading_key(candidate.syllables.iter().map(String::as_str)),
        };
        let mut abbreviation = String::new();
        let (consumed, input) = match candidate.kind {
            CandidateKind::Chinese => {
                self.learner.record(candidate);
                let (consumed, input) = self.consumed_by(candidate);
                let input = picked_syllable.unwrap_or(input);
                self.learner
                    .record_choice(&input, &reading, &candidate.text);
                abbreviation = self.abbreviation_key(&candidate.syllables, &input);
                if !abbreviation.is_empty() {
                    self.learner
                        .record_choice(&abbreviation, "", &candidate.text);
                }
                typos = self.accepted_typos(candidate);
                (consumed, input)
            }
            // 形码的候选没有音节，对不上拼音；编码是整段一起敲的，上屏吃掉整个作用域
            CandidateKind::Code => {
                self.learner.record(candidate);
                let (consumed, input) = self.whole_scope();
                self.learner
                    .record_choice(&input, &reading, &candidate.text);
                (consumed, input)
            }
            // 英文词带出的 emoji、颜文字、符号没有音节，和英文词一样对应整段作用域
            kind if kind.follows_word() && candidate.syllables.is_empty() => self.whole_scope(),
            CandidateKind::Sentence => {
                typos = self.accepted_typos(candidate);
                self.consumed_by(candidate)
            }
            // emoji、颜文字、符号按它对应词的音节消耗拼音，不记学习
            CandidateKind::Emoji | CandidateKind::Kaomoji | CandidateKind::Symbol => {
                self.consumed_by(candidate)
            }
            // 云端词是针对整段作用域要的（拼音可能有错，按音节对不上），上屏吃掉整段；词库里没有的记成用户词
            CandidateKind::Cloud => {
                if let Some(syllables) = self.learned_syllables(candidate) {
                    let learned = Candidate {
                        syllables,
                        ..candidate.clone()
                    };
                    if !self.knows_word(&learned) {
                        self.learner.learn_word(&learned.text, &learned.syllables);
                    }
                }
                self.learner.record(candidate);
                let (consumed, input) = self.whole_scope();
                self.learner
                    .record_choice(&input, &reading, &candidate.text);
                (consumed, input)
            }
            // 模型直接生成的整句没有音节对齐（`yongdockerbushuhenfangbian` 的 `docker` 不是拼音），
            // 按音节消耗拼音对不上，吃掉整段作用域；也因此没法拆成词记学习
            CandidateKind::Generated => self.whole_scope(),
            // 英文词与快捷候选对应整段作用域；选中的英文词记次数并进个人英文词表，下次同样的前缀它靠前
            CandidateKind::English | CandidateKind::Shortcut | CandidateKind::Custom(_) => {
                if candidate.kind == CandidateKind::English {
                    self.learner.record(candidate);
                    self.learner.learn_english(&candidate.text);
                }
                self.whole_scope()
            }
        };
        self.apply_retraction(&input, &reading, &candidate.text);
        self.recording.clear();
        for (typed, intended) in &typos {
            tracing::debug!(typed, intended, "记录敲错");
            self.learner.record_typo(typed, intended);
        }
        let mut keys =
            self.composition.scope()[..consumed.min(self.composition.scope().len())].to_owned();
        // 输入日志按实际敲键原样记：辅码态把触发键与码段接在拼音后面（"kaifa;kf"），
        // replay 逐键重喂时不需要任何特殊逻辑
        if let Some(code) = &self.aux_code {
            keys.push(self.aux_code_key);
            keys.push_str(code);
        }
        let log_id = self.log_commit(&keys, &candidate.text, source);
        self.meter_commit(&candidate.text, source, false);
        // 上屏带译词的中文候选：那一刻用户看着这条译词，记进词汇（英文候选的中文释义不是学习语言，不记；
        // 自定义短语不标译文）。壳按布局下标上屏时，候选可能是从 `query()` 直接拿的、没经过 `annotate`：
        // 这时照候选窗的查法补一份（[`Self::displayed_translation`]）。`candidate` 在开头已换回简体，
        // 繁体输出开着时也是按简体查释义表，与 `annotate` 一致。
        let can_record_vocab = !self.private
            && !matches!(
                candidate.kind,
                CandidateKind::English | CandidateKind::Custom(_)
            );
        let fallback = (can_record_vocab && candidate.translation.is_none())
            .then(|| self.displayed_translation(candidate.kind, &candidate.text))
            .flatten();
        let translation = can_record_vocab
            .then(|| candidate.translation.as_ref().or(fallback.as_ref()))
            .flatten();
        if let Some(translation) = translation {
            for (index, sense) in translation.senses().iter().enumerate() {
                self.vocabulary.record_commit(
                    translation.language,
                    &sense.text,
                    used_sense == Some(index),
                );
                self.examples
                    .note_word(translation.language, &sense.text, &candidate.text);
            }
            self.record_encounter(&candidate.text, translation, used_sense.unwrap_or(0));
        } else if matches!(
            candidate.kind,
            CandidateKind::Sentence | CandidateKind::Generated
        ) {
            self.translate_for_encounter(&candidate.text);
        }
        // 词库里有、释义表里没有的词：交给释义兜底在后台问云端，写进个人释义表，下次就有译词；私密输入中不问
        if matches!(
            candidate.kind,
            CandidateKind::Chinese | CandidateKind::Cloud | CandidateKind::Code
        ) && self.gloss_filler.is_enabled()
            && !self.private
            && self.translator.language() != Language::Chinese
            && self.translator.translate(&candidate.text).is_none()
        {
            self.gloss_filler
                .request(self.translator.language(), &candidate.text);
        }
        self.composition.drain_prefix(consumed);
        // 上屏即收尾：码段清空、回初始态（数字键与「标点先上屏」都走这里）
        self.aux_code = None;
        let buffer_left = !self.composition.is_empty();
        if candidate.kind != CandidateKind::Code {
            self.chain.clear_code_words();
        }
        match candidate.kind {
            CandidateKind::Code => {
                self.record_word(
                    &candidate.text,
                    &[],
                    EXPLICIT_TRANSITION_WEIGHT,
                    false,
                    buffer_left,
                );
                if source == InputSource::Translation {
                    self.chain.clear_code_words();
                } else {
                    self.learn_code_phrase(&candidate.text);
                }
            }
            CandidateKind::Chinese | CandidateKind::Cloud => {
                let explicit = self.learner.weight(&candidate.text) > 0;
                self.record_word(
                    &candidate.text,
                    &candidate.syllables,
                    EXPLICIT_TRANSITION_WEIGHT,
                    true,
                    buffer_left,
                );
                // 挑字挑出来的字：用户亲手点的，即使只有一个音节也当「选过一次」记进词频，
                // 下次打这个音节它排前面。整段拼音选完时的合成词由 `finish_buffer` 照常记。
                if picked_char && !explicit {
                    self.learner.record(candidate);
                }
            }
            CandidateKind::Sentence => match sentence_words {
                Some(words) => {
                    // 句末的英文词（我想学好rust 的 rust）记进个人英文词表，和英文候选上屏一样
                    if let Some(word) = words.last().filter(|w| is_english_word(w)) {
                        self.learner.learn_english(&word.text);
                    }
                    // 紧接着同一段拼音里自选的词（`jidiaole` 选了 挤，剩下的 掉了 走整句）：接缝是用户自己定的，
                    // 第一个词的转移按自选记双份。不参与两词造词：我 + 的… 这种接缝太常见、转移计数早就够了，
                    // 会把 我的 一类造成用户词；整段合成词由 [`Self::finish_buffer`] 管
                    let junction = self.chain.same_buffer() && self.chain.previous().is_some();
                    let last = words.len() - 1;
                    for (index, word) in words.iter().enumerate() {
                        let times = if index == 0 && junction {
                            EXPLICIT_TRANSITION_WEIGHT
                        } else {
                            1
                        };
                        self.record_word(
                            &word.text,
                            &word.syllables,
                            times,
                            false,
                            buffer_left || index < last,
                        );
                    }
                }
                None => self.chain.reset(),
            },
            CandidateKind::English
            | CandidateKind::Shortcut
            | CandidateKind::Custom(_)
            | CandidateKind::Emoji
            | CandidateKind::Kaomoji
            | CandidateKind::Symbol
            | CandidateKind::Generated => self.chain.reset(),
        }
        // 这段拼音上屏完了：分几次选完的合起来看；一次选中的整句只看由几个多字词拼成的短句（陌生词 交易中心 = 交易 + 中心），
        // 带单字的（想开发、对每条）多半是句子不是词，每句都记的话用户词一周就涨上千条
        let phrase = if buffer_left {
            None
        } else if split {
            self.finish_buffer(BUFFER_PHRASE_MAX_CHARS)
        } else if candidate.kind == CandidateKind::Sentence
            && self
                .chain
                .buffer_words()
                .iter()
                .all(|(text, _)| text.chars().count() > 1)
        {
            self.finish_buffer(SENTENCE_WORD_MAX_CHARS)
        } else {
            None
        };
        self.punctuation.note_committed(&candidate.text);
        self.note_text(&candidate.text);
        let learned = matches!(
            candidate.kind,
            CandidateKind::Chinese
                | CandidateKind::Code
                | CandidateKind::Cloud
                | CandidateKind::Sentence
        );
        // 自动空格补在上屏文本里，退格撤销按补过空格的字数数；自定义短语与快捷候选是用户 / 规则给定的原文，不改
        let verbatim = matches!(
            candidate.kind,
            CandidateKind::Custom(_) | CandidateKind::Shortcut
        );
        let text = if self.auto_space && !verbatim {
            crate::spacing::space_inner(&output)
        } else {
            output
        };
        let commit = if learned {
            LastCommit {
                code_completion_anchor: candidate.kind == CandidateKind::Code
                    && source != InputSource::Translation,
                // 文本是学习键，记简体；字符数按真正上屏的那份算，退格撤销数的是屏幕上的字
                text: candidate.text.clone(),
                chars: text.chars().count(),
                tail: text.chars().last(),
                input,
                chosen: matches!(
                    candidate.kind,
                    CandidateKind::Chinese | CandidateKind::Code | CandidateKind::Cloud
                )
                .then(|| candidate.text.clone()),
                choice: matches!(
                    candidate.kind,
                    CandidateKind::Chinese | CandidateKind::Code | CandidateKind::Cloud
                )
                .then(|| Choice {
                    reading: reading.clone(),
                    text: candidate.text.clone(),
                    abbreviation,
                }),
                transitions: std::mem::take(&mut self.recording),
                typos,
                erased: 0,
                log_id,
                phrase,
            }
        } else {
            let mut plain = LastCommit::plain(&candidate.text);
            plain.chars = text.chars().count();
            plain.tail = text.chars().last();
            plain
        };
        self.remember_commit(commit);
        text
    }

    /// 最近删掉的上屏里有一次是同一段拼音（或它的前缀，或纠错后的读音与删掉那次完全一致）、这次却选了别的词：把那次记的学习退回去。
    /// 删掉几个词再从头重打是常事（「沃德 书」删掉重打成「我的 书」），所以往前找最近一次删干净的同段拼音；
    /// 重打后选的还是同一个词就不算选错，只把那条记录丢掉。这次的拼音与删掉的哪次都对不上时，删掉的那些当作在改别处，全忘掉。
    pub(super) fn apply_retraction(&mut self, input: &str, reading: &str, text: &str) {
        let Some(index) = self.recent_commits.iter().rposition(|c| {
            c.is_erased() && (c.same_input(input) || (!reading.is_empty() && c.input == reading))
        }) else {
            // 删掉的那次拼音与这次相近但不同（wode 删了重打 wodi）：重打了键，记进输入日志给敲错纠正当样本；学习不动
            if let Some(erased) = self
                .recent_commits
                .iter()
                .rev()
                .find(|c| c.is_erased() && is_retyped(&c.input, input))
            {
                self.logger.record(InputLogEntry::Retype {
                    before: erased.input.clone(),
                    after: input.to_owned(),
                    of: erased.log_id,
                });
            }
            self.recent_commits.retain(|c| !c.is_erased());
            return;
        };
        let last = self.recent_commits.remove(index);
        if last.text == text {
            return;
        }
        tracing::debug!(retracted = %last.text, chosen = %text, "retracting learning from previous commit");
        self.logger.record(InputLogEntry::Retract {
            of: last.log_id,
            text: last.text.clone(),
            chosen: text.to_owned(),
        });
        if let Some(chosen) = &last.chosen {
            self.learner.unrecord(chosen);
        }
        if let Some(choice) = &last.choice {
            self.learner
                .unrecord_choice(&last.input, &choice.reading, &choice.text);
            if !choice.abbreviation.is_empty() {
                self.learner
                    .unrecord_choice(&choice.abbreviation, "", &choice.text);
            }
        }
        for transition in &last.transitions {
            self.learner.unrecord_transition(
                transition.context(),
                &transition.word,
                transition.times,
            );
        }
        for (typed, intended) in &last.typos {
            self.learner.unrecord_typo(typed, intended);
        }
        if let Some(phrase) = &last.phrase {
            let choice = &phrase.choice;
            if phrase.created {
                self.learner.forget(&choice.text);
                *self.correction_cache.borrow_mut() = None;
            } else {
                self.learner
                    .unrecord_choice(&phrase.key, &choice.reading, &choice.text);
                if !choice.abbreviation.is_empty() {
                    self.learner
                        .unrecord_choice(&choice.abbreviation, "", &choice.text);
                }
            }
        }
    }

    /// 这个候选上屏算接受了哪些音节级敲错：词图里靠敲错变体对上的音节，加上整段纠错落在的那个音节（吃到了编辑处才算）。
    /// 双拼不记（键与全拼对不上）。
    pub(super) fn accepted_typos(&self, candidate: &Candidate) -> Vec<(String, String)> {
        let keys = self.composition.scope();
        if self.nine_key || self.decode(keys).is_some() {
            return Vec::new();
        }
        match self.active_correction(keys) {
            Some(c) => {
                let alignment = self.align(&c.corrected, &candidate.syllables);
                let mut typos = alignment.typos;
                typos.extend(c.typo_pair(alignment.consumed));
                typos
            }
            None => self.align(keys, &candidate.syllables).typos,
        }
    }

    /// 整句候选对应的词序列：重算一次整句转换，文本对得上才算（对不上说明候选来自别处，不记）。
    /// 末尾是英文词的整句（我想学好rust）先按头段试，英文词作为最后一个词（音节就是敲的字母）。
    pub(super) fn sentence_words(
        &self,
        candidate: &Candidate,
    ) -> Option<Vec<sentence::SentenceWord>> {
        let scope = self.composition.scope();
        if self.nine_key {
            return self.nine_key_sentence_words(candidate);
        }
        if self.decode(scope).is_none()
            && let Some(tail) = self.split_english_tail(scope)
            && let Some(words) = self.mixed_words(scope, &tail, &candidate.text)
        {
            return Some(words);
        }
        // 混输：候选的文本可能来自任意一条读法的整句转换，逐条对上就取那条的词序列
        let readings = self.decode_readings(scope);
        if !readings.is_empty() {
            for decoded in &readings {
                let Some(segmentation) = decoded.segmentation() else {
                    continue;
                };
                if let Some(conversion) = self.convert_sentence(&segmentation.patterns(), true)
                    && conversion.text == candidate.text
                {
                    return Some(conversion.words);
                }
            }
            return None;
        }
        let conversion = match self.active_correction(scope) {
            Some(c) => self.convert_sentence(&c.segmentation.patterns(), false)?,
            None => {
                let (segmentations, _) = segment_longest_prefix(scope).ok()?;
                self.convert_sentence(&segmentations.first()?.patterns(), true)?
            }
        };
        (conversion.text == candidate.text).then_some(conversion.words)
    }

    /// 头段拼音的转换加上英文尾段，与 `text` 对得上时的词序列。
    fn mixed_words(
        &self,
        scope: &str,
        tail: &EnglishTail,
        text: &str,
    ) -> Option<Vec<sentence::SentenceWord>> {
        let segmentations = parser::segment(&scope[..tail.head_len]).ok()?;
        let mut conversion = self.convert_sentence(&segmentations.first()?.patterns(), true)?;
        conversion.text.push_str(&tail.word);
        if conversion.text != text {
            return None;
        }
        conversion.words.push(sentence::SentenceWord {
            text: tail.word.clone(),
            syllables: vec![scope[tail.head_len..].to_owned()],
            placeholder: false,
        });
        Some(conversion.words)
    }

    /// 候选消耗多少作用域字节，以及按输入串记学习用的键（候选覆盖的那段全拼字母）。
    /// 纠错生效时按纠正后的拼音算，再按那处编辑换算回原串；双拼按解出的全拼算，再换算回键数。
    pub(super) fn consumed_by(&self, candidate: &Candidate) -> (usize, String) {
        let keys = self.composition.scope();
        // 九宫格：按音节长度消耗，学习键用候选自己的拼音（与全拼共用）
        if self.nine_key {
            return (
                self.nine_key_consumed(candidate),
                candidate.syllables.concat(),
            );
        }
        // 混输时候选可能来自全拼或交替读法：挑对得上最多音节的那条读法换算键数与学习键
        let readings = self.decode_readings(keys);
        if !readings.is_empty() {
            let mut best: Option<(usize, String)> = None;
            for decoded in &readings {
                let pinyin_len = self.align(decoded.pinyin(), &candidate.syllables).consumed;
                if pinyin_len == 0 {
                    continue;
                }
                let consumed = decoded.keys_for(pinyin_len);
                if best
                    .as_ref()
                    .is_none_or(|(keys_used, _)| consumed > *keys_used)
                {
                    best = Some((consumed, choice_key(decoded.pinyin(), pinyin_len)));
                }
            }
            if let Some(best) = best {
                return best;
            }
        }
        let consumed = match self.active_correction(keys) {
            Some(c) => c
                .edit
                .to_original(self.align(&c.corrected, &candidate.syllables).consumed)
                .min(keys.len()),
            None => self.align(keys, &candidate.syllables).consumed,
        };
        (consumed, choice_key(keys, consumed))
    }

    /// 整段作用域对应的候选（英文词、云端词、快捷候选）：吃掉全部键，学习键是整段全拼。
    pub(super) fn whole_scope(&self) -> (usize, String) {
        let keys = self.composition.scope();
        let input = match self.decode(keys) {
            Some(decoded) => choice_key(decoded.pinyin(), decoded.pinyin().len()),
            None => choice_key(keys, keys.len()),
        };
        (keys.len(), input)
    }

    /// 一个中文词上屏了：记 `times` 份转移、推进链；`auto_word` 为真（用户自己选的词）时，
    /// 紧接着上一个词、合起来词库里没有、且这条接续记够次数还自动造词。
    pub(super) fn record_word(
        &mut self,
        text: &str,
        syllables: &[String],
        times: u32,
        auto_word: bool,
        buffer_left: bool,
    ) {
        self.learner
            .record_transition(self.chain.context(), text, times);
        self.recording
            .push(Transition::new(self.chain.context(), text, times));
        if auto_word {
            let threshold = if self.chain.same_buffer() {
                AUTO_WORD_THRESHOLD_SAME_BUFFER
            } else {
                AUTO_WORD_THRESHOLD
            };
            self.try_auto_word(text, syllables, threshold);
        }
        self.chain.advance(text, syllables, buffer_left);
    }

    /// 上一个词 + 这个词合成用户词的条件见 [`AUTO_WORD_THRESHOLD`]。
    pub(super) fn try_auto_word(&mut self, text: &str, syllables: &[String], threshold: u32) {
        let Some(previous) = self.chain.previous().map(str::to_owned) else {
            return;
        };
        // 同一个词连打几遍（试输入、强调）不是在造新词：屎山 + 屎山 不合成 屎山屎山
        if previous == text {
            return;
        }
        let joined = format!("{previous}{text}");
        let chars = joined.chars().count();
        let mut joined_syllables = self.chain.previous_syllables().to_vec();
        joined_syllables.extend(syllables.iter().cloned());
        if chars > AUTO_WORD_MAX_CHARS || chars != joined_syllables.len() {
            return;
        }
        // 这条转移刚记过，计数已含本次；阈值按「选了几次」算，计数是按份记的
        let seen = self
            .learner
            .user_ngram()
            .map_or(0, |b| b.pair(Some(&previous), text));
        if seen < threshold * EXPLICIT_TRANSITION_WEIGHT {
            return;
        }
        let candidate = Candidate {
            text: joined,
            kind: CandidateKind::Chinese,
            syllables: joined_syllables,
            reading: None,
            translation: None,
            aux_code: None,
        };
        if self.knows_word(&candidate) {
            return;
        }
        tracing::debug!(text = %candidate.text, "自动造词");
        self.learner
            .learn_word(&candidate.text, &candidate.syllables);
        self.learner.record(&candidate);
    }

    /// 选了一个多音节词时它的简拼记录键（[`ABBREVIATION_CHOICE_PREFIX`] + 各音节首字母）：用全拼选过的词，
    /// 下次打简拼也排在前面（`shishan` 选过 屎山，`ss` 也排它在前）。和真在简拼下的选择分开记：
    /// 在 `zj` 下选过 自己 的不被全拼选的 直接 盖过，`cd` 原样上屏的英文也不被全拼选的 才对 挤到后面。
    /// 只有全拼这样记：双拼、注音、九宫格的同一串键是别的意思；不足两个音节或就是敲的那串键时为空串。
    pub(super) fn abbreviation_key(&self, syllables: &[String], input: &str) -> String {
        if syllables.len() < 2 || self.shuangpin.is_some() || self.zhuyin || self.nine_key {
            return String::new();
        }
        let key: String = syllables.iter().filter_map(|s| s.chars().next()).collect();
        if key == input {
            String::new()
        } else {
            format!("{ABBREVIATION_CHOICE_PREFIX}{key}")
        }
    }

    /// 用户词（自造词、接受过的云端词）里有这个词（同音节）。
    pub(super) fn is_user_word(&self, candidate: &Candidate) -> bool {
        let patterns: Vec<_> = candidate
            .syllables
            .iter()
            .map(|s| qingjian_dictionary::SyllablePattern::complete(s))
            .collect();
        !patterns.is_empty()
            && self.learner.user_words().is_some_and(|words| {
                words
                    .lookup_exact(&patterns)
                    .iter()
                    .any(|hit| hit.text == candidate.text)
            })
    }

    /// 主词库或用户词里是否已有这个词（同音节）。
    pub(super) fn knows_word(&self, candidate: &Candidate) -> bool {
        let syllables: Vec<&str> = candidate.syllables.iter().map(String::as_str).collect();
        if syllables.is_empty() {
            return true;
        }
        let known = |dictionary: &Dictionary| {
            dictionary
                .lookup(&syllables, false)
                .iter()
                .any(|hit| hit.exact && hit.text == candidate.text)
        };
        self.all_dictionaries().into_iter().any(known)
    }
}

/// 整句路径上的词是英文词（`woxiangxuehaorust` 的 rust）：不是占位音节、全是字母。
fn is_english_word(word: &sentence::SentenceWord) -> bool {
    !word.placeholder && !word.text.is_empty() && word.text.bytes().all(|b| b.is_ascii_alphabetic())
}

/// 删掉重打的键串算不算「同一段拼音打错了」：都够长、不相等、编辑距离不超过 [`RETYPE_MAX_EDITS`]。
/// 差得更多的是在改别的内容，不算。
fn is_retyped(before: &str, after: &str) -> bool {
    before.len() >= RETYPE_MIN_LETTERS
        && after.len() >= RETYPE_MIN_LETTERS
        && before != after
        && edit_distance(before, after) <= RETYPE_MAX_EDITS
}

/// 跨上屏重打的键串最少几个字母才算数。
const RETYPE_MIN_LETTERS: usize = 3;

/// 跨上屏重打最多差几处编辑。
const RETYPE_MAX_EDITS: usize = 2;
