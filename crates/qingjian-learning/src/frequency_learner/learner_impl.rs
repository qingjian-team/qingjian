//! `Learner` trait 的实现：Engine 上屏 / 撤销 / 删候选时调进来的记账。

use super::decay::Decay;
use super::{
    AUTO_WORD_PROMOTE_COUNT, FrequencyLearner, MAX_CHOICE_ENTRIES, MAX_DEMOTION, RAW_MARK,
};
use foldhash::HashMap;
use qingjian_core::sentence::{Context, UserNgram};
use qingjian_core::{Candidate, Forgotten, Learner, SkippedDelta};
use qingjian_dictionary::{CodeTable, Dictionary, WordList};

/// 这次选择要不要在读音键上另记一份：换个打法（`wod` / 双拼对全拼读音）也认账。
/// 候选盖满整段时读音与字面相同，只记一份；单字母简拼不泛化——那里翻页选词的意图太弱，
/// 带进全拼键会反过来压用户后来认真打的（`g` 选的 该 压住 `gai` 下的 改）。
fn generalizes(input: &str, reading: &str) -> bool {
    !reading.is_empty() && reading != input && input.len() >= 2
}

/// 选择的计数表里记一份；同一 (键, 词) 已有条目就累加。
fn bump_choice(choices: &mut HashMap<String, HashMap<String, u32>>, key: &str, text: &str) {
    *choices
        .entry(key.to_owned())
        .or_default()
        .entry(text.to_owned())
        .or_default() += 1;
}

/// 从选择的计数表里退回一份，空了连键一起删。
fn remove_choice(choices: &mut HashMap<String, HashMap<String, u32>>, key: &str, text: &str) {
    let Some(texts) = choices.get_mut(key) else {
        return;
    };
    if let Some(count) = texts.get_mut(text) {
        *count = count.saturating_sub(1);
        if *count == 0 {
            texts.remove(text);
        }
    }
    if texts.is_empty() {
        choices.remove(key);
    }
}

/// 键下的选择次数。
fn lookup_choice(choices: &HashMap<String, HashMap<String, u32>>, key: &str, text: &str) -> u32 {
    choices
        .get(key)
        .and_then(|texts| texts.get(text))
        .copied()
        .unwrap_or(0)
}

impl Learner for FrequencyLearner {
    fn record(&mut self, candidate: &Candidate) {
        self.tick();
        let now = self.today.get();
        let entry = self
            .counts
            .entry(candidate.text.clone())
            .or_insert_with(|| Decay::from_parts(0, now));
        entry.record(1, now);
        let count = entry.count;
        self.dirty = true;
        // 低意图系统自动造词被用户复用满阈值后自动转正为高意图用户词
        if count >= AUTO_WORD_PROMOTE_COUNT && self.auto_words.remove(&candidate.text) {
            self.words_dirty = true;
            self.rebuild_words();
            tracing::debug!(text = %candidate.text, count, "auto user word promoted to manual tier");
        }
        tracing::debug!(text = %candidate.text, "记录用户选择");
    }

    fn weight(&self, text: &str) -> u32 {
        self.counts
            .get(text)
            .map_or(0, |entry| self.effective_word(text, entry))
    }

    fn has_weights(&self) -> bool {
        !self.counts.is_empty()
    }

    fn record_choice(&mut self, input: &str, reading: &str, text: &str) {
        if input.is_empty() || text.is_empty() {
            return;
        }
        self.tick();
        bump_choice(&mut self.choices, input, text);
        if generalizes(input, reading) {
            bump_choice(&mut self.choices, reading, text);
        }
        self.choices_dirty = true;
        if self.choice_count() > MAX_CHOICE_ENTRIES {
            self.decay_choices();
        }
        tracing::debug!(input, reading = %reading, text, "记录输入串下的选择");
    }

    fn choice_weight(&self, input: &str, text: &str) -> u32 {
        lookup_choice(&self.choices, input, text)
    }

    fn has_choices_for(&self, input: &str) -> bool {
        self.choices.contains_key(input)
    }

    fn has_chinese_choice_for(&self, input: &str) -> bool {
        self.choices.get(input).is_some_and(|texts| {
            texts
                .keys()
                .any(|text| !text.bytes().any(|b| b.is_ascii_alphabetic()))
        })
    }

    fn record_raw(&mut self, input: &str) {
        self.record_choice(input, "", RAW_MARK);
    }

    fn unrecord(&mut self, text: &str) {
        self.tick();
        if let Some(entry) = self.counts.get_mut(text) {
            entry.unrecord(1);
            if entry.count == 0 {
                self.counts.remove(text);
            }
            self.dirty = true;
            tracing::debug!(text, "撤销用户选择");
        }
    }

    fn unrecord_choice(&mut self, input: &str, reading: &str, text: &str) {
        remove_choice(&mut self.choices, input, text);
        if generalizes(input, reading) {
            remove_choice(&mut self.choices, reading, text);
        }
    }

    fn unrecord_transition(&mut self, context: Context<'_>, word: &str, times: u32) {
        self.ngram.unrecord(context, word, times);
        self.ngram_dirty = true;
    }

    fn forget_pair(&mut self, previous: &str, word: &str) -> bool {
        let removed = self.ngram.forget_pair(previous, word) > 0;
        self.ngram_dirty |= removed;
        removed
    }

    fn raw_count(&self, input: &str) -> u32 {
        self.choice_weight(input, RAW_MARK)
    }

    fn learn_word(&mut self, text: &str, syllables: &[String]) {
        if text.is_empty() || syllables.is_empty() {
            return;
        }
        let pinyin = syllables.join(" ");
        let promoted = self.auto_words.remove(text);
        let changed = self.words.insert(text.to_owned(), pinyin.clone()) != Some(pinyin);
        if !changed && !promoted {
            return;
        }
        self.words_dirty = true;
        self.rebuild_words();
        tracing::debug!(text, ?syllables, "recorded manual user word");
    }

    fn learn_auto_word(&mut self, text: &str, syllables: &[String]) {
        if text.is_empty() || syllables.is_empty() {
            return;
        }
        // 已作为高意图用户词存在时不降级
        if self.words.contains_key(text) && !self.auto_words.contains(text) {
            return;
        }
        let pinyin = syllables.join(" ");
        let inserted_auto = self.auto_words.insert(text.to_owned());
        let changed = self.words.insert(text.to_owned(), pinyin.clone()) != Some(pinyin);
        if !changed && !inserted_auto {
            return;
        }
        self.words_dirty = true;
        self.rebuild_words();
        tracing::debug!(text, ?syllables, "recorded auto user word");
    }

    fn is_auto_user_word(&self, text: &str) -> bool {
        self.auto_words.contains(text)
    }

    fn has_user_word(&self, text: &str) -> bool {
        self.words.contains_key(text)
    }

    fn penalize_skipped(&mut self, input: &str, text: &str) -> SkippedDelta {
        if input.is_empty() || text.is_empty() {
            return SkippedDelta::default();
        }
        let user_pinyin = self.words.get(text).cloned();
        let is_user_word = user_pinyin.is_some();
        // 非用户词的两字普通词库词单次跳过不打穿两字门槛，避免正常改选误伤常用两字词
        if !is_user_word && text.chars().count() < 3 {
            return SkippedDelta::default();
        }
        self.tick();
        let mut choice_delta = 0;
        let mut count_delta = 0;
        let mut prev_last_used = 0;
        // 1. 衰减该输入串下被跳过词的选择计数（减半，1 → 0 移除），让误学词 2–3 次内自然让位
        if let Some(texts) = self.choices.get_mut(input) {
            if let Some(count) = texts.get_mut(text) {
                let prev = *count;
                let next = prev / 2;
                choice_delta = prev - next;
                if next == 0 {
                    texts.remove(text);
                } else {
                    *count = next;
                }
                self.choices_dirty = true;
            }
            if texts.is_empty() {
                self.choices.remove(input);
            }
        }
        // 2. 仅当本次跳过发生在用户词自己的完整拼音（如 `gangwangshuole` 跳过 `钢网说了`）时，
        // 才同步减半其全局词频；简拼场景（如 `ss` 跳过 `屎山` 改选 `所示`）只减简拼下的选择记忆，
        // 绝不误伤全拼 `shishan` 下的全局词频。
        let matches_full_pinyin = user_pinyin
            .as_deref()
            .is_some_and(|pinyin| pinyin.split_whitespace().collect::<String>() == input);
        if matches_full_pinyin && let Some(entry) = self.counts.get_mut(text) {
            let prev = entry.count;
            let next = prev / 2;
            count_delta = prev - next;
            prev_last_used = entry.last_used;
            if next == 0 {
                self.counts.remove(text);
            } else {
                entry.count = next;
            }
            self.dirty = true;
        }
        tracing::debug!(
            input,
            text,
            is_user_word,
            choice_delta,
            count_delta,
            prev_last_used,
            "penalized skipped lead candidate"
        );
        SkippedDelta {
            choice_delta,
            count_delta,
            prev_last_used,
        }
    }

    fn restore_skipped(&mut self, input: &str, text: &str, delta: SkippedDelta) {
        if input.is_empty() || text.is_empty() || delta.is_empty() {
            return;
        }
        if delta.choice_delta > 0 {
            let entry = self
                .choices
                .entry(input.to_owned())
                .or_default()
                .entry(text.to_owned())
                .or_insert(0);
            *entry = entry.saturating_add(delta.choice_delta);
            self.choices_dirty = true;
        }
        if delta.count_delta > 0 {
            self.counts
                .entry(text.to_owned())
                .and_modify(|e| {
                    e.count = e.count.saturating_add(delta.count_delta);
                    e.last_used = delta.prev_last_used;
                })
                .or_insert_with(|| Decay::from_parts(delta.count_delta, delta.prev_last_used));
            self.dirty = true;
        }
        tracing::debug!(
            input,
            text,
            choice_delta = delta.choice_delta,
            count_delta = delta.count_delta,
            prev_last_used = delta.prev_last_used,
            "restored skipped lead penalty on retraction"
        );
    }

    fn user_words(&self) -> Option<&Dictionary> {
        self.user_dictionary.as_ref()
    }

    fn learn_code_word(&mut self, scheme: &str, text: &str, code: &str) {
        self.code_words.learn(scheme, text, code);
    }

    fn user_code_words(&self, scheme: &str) -> Option<&CodeTable> {
        self.code_words.table(scheme)
    }

    fn learn_english(&mut self, word: &str) {
        if word.is_empty() {
            return;
        }
        self.tick();
        let now = self.today.get();
        let entry = self
            .english
            .entry(word.to_ascii_lowercase())
            .or_insert_with(|| (word.to_owned(), Decay::from_parts(0, now)));
        // 写法跟着最近一次敲的走：句首敲过一次 `Hello`，之后敲回 `hello` 就改回来
        word.clone_into(&mut entry.0);
        entry.1.record(1, now);
        let count = entry.1.count;
        self.english_dirty = true;
        self.rebuild_english();
        tracing::debug!(word, count, "记录个人英文词");
    }

    fn user_english(&self) -> Option<&WordList> {
        self.english_list.as_ref()
    }

    fn record_transition(&mut self, context: Context<'_>, word: &str, times: u32) {
        if word.is_empty() || times == 0 {
            return;
        }
        self.ngram.record_times(context, word, times);
        self.ngram_dirty = true;
        tracing::debug!(?context, word, times, "记录词转移");
    }

    fn user_ngram(&self) -> Option<&UserNgram> {
        (!self.ngram.is_empty()).then_some(&self.ngram)
    }

    fn record_typo(&mut self, typed: &str, intended: &str) {
        if typed.is_empty() || intended.is_empty() {
            return;
        }
        self.tick();
        let now = self.today.get();
        self.typos
            .entry(typed.to_owned())
            .or_default()
            .entry(intended.to_owned())
            .or_insert_with(|| Decay::from_parts(0, now))
            .record(1, now);
        self.typos_dirty = true;
        tracing::debug!(typed, intended, "记录敲错");
    }

    fn unrecord_typo(&mut self, typed: &str, intended: &str) {
        let Some(intended_counts) = self.typos.get_mut(typed) else {
            return;
        };
        if let Some(entry) = intended_counts.get_mut(intended) {
            entry.unrecord(1);
            if entry.count == 0 {
                intended_counts.remove(intended);
            }
            self.typos_dirty = true;
        }
        if intended_counts.is_empty() {
            self.typos.remove(typed);
        }
    }

    fn typo_count(&self, typed: &str, intended: &str) -> u32 {
        self.typos
            .get(typed)
            .and_then(|intended_counts| intended_counts.get(intended))
            .map_or(0, |entry| self.effective(entry))
    }

    fn set_decay_half_life(&mut self, days: f64) {
        self.set_half_life_days(days);
    }

    fn forget(&mut self, text: &str) -> Forgotten {
        let mut forgotten = Forgotten {
            user_word: self.code_words.forget(text),
            ..Forgotten::default()
        };
        if self.words.remove(text).is_some() {
            self.auto_words.remove(text);
            forgotten.user_word = true;
            self.words_dirty = true;
            self.rebuild_words();
        }
        if self.counts.remove(text).is_some() {
            forgotten.learning = true;
            self.dirty = true;
        }
        let mut emptied = Vec::new();
        for (input, texts) in &mut self.choices {
            if texts.remove(text).is_some() {
                forgotten.learning = true;
                self.choices_dirty = true;
                if texts.is_empty() {
                    emptied.push(input.clone());
                }
            }
        }
        for input in emptied {
            self.choices.remove(&input);
        }
        if self.ngram.forget_word(text) > 0 {
            forgotten.learning = true;
            self.ngram_dirty = true;
        }
        tracing::debug!(text, ?forgotten, "删除词");
        forgotten
    }

    fn demote(&mut self, input: &str, text: &str) {
        self.tick();
        let now = self.today.get();
        let count = self
            .demoted
            .entry(input.to_owned())
            .or_default()
            .entry(text.to_owned())
            .or_default();
        *count = (*count + 1).min(MAX_DEMOTION);
        self.demoted_days
            .insert((input.to_owned(), text.to_owned()), now);
        self.demoted_dirty = true;
        tracing::debug!(input, text, times = *count, "降权");
    }

    fn undemote(&mut self, input: &str, text: &str) -> bool {
        let Some(texts) = self.demoted.get_mut(input) else {
            return false;
        };
        let removed = texts.remove(text).is_some();
        if texts.is_empty() {
            self.demoted.remove(input);
        }
        if removed {
            self.demoted_days
                .remove(&(input.to_owned(), text.to_owned()));
        }
        self.demoted_dirty |= removed;
        removed
    }

    fn demotion(&self, input: &str, text: &str) -> u32 {
        lookup_choice(&self.demoted, input, text)
    }

    fn block_cloud(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() {
            return false;
        }
        self.tick();
        let now = self.today.get();
        let inserted = self.cloud_blocked.insert(text.to_owned());
        self.cloud_blocked_days.insert(text.to_owned(), now);
        self.cloud_blocked_dirty |= inserted;
        if inserted {
            tracing::debug!(text, "cloud prediction blocked");
        }
        inserted
    }

    fn is_cloud_blocked(&self, text: &str) -> bool {
        self.cloud_blocked.contains(text.trim())
    }

    fn has_learning(&self, text: &str) -> bool {
        self.words.contains_key(text)
            || self.counts.contains_key(text)
            || self.code_words.contains(text)
            || self.choices.values().any(|texts| texts.contains_key(text))
            || self.english.contains_key(&text.to_ascii_lowercase())
    }

    fn forget_english(&mut self, word: &str) -> bool {
        if self.english.remove(&word.to_ascii_lowercase()).is_none() {
            return false;
        }
        self.english_dirty = true;
        self.rebuild_english();
        true
    }

    fn flush(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        // 写盘前先合并另一进程（如设置程序）的删改与清空，防止本地旧内存盖掉外部操作。
        let _ = self.sync_from_disk();
        self.tick();
        if self.dirty {
            match self.save_to(&path) {
                Ok(()) => {
                    tracing::info!(path = %path.display(), entries = self.counts.len(), "user frequencies saved")
                }
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "failed to save user frequencies")
                }
            }
        }
        if self.code_words.dirty
            && let Err(error) = self
                .code_words
                .save(&path.with_file_name("user-code-words.tsv"))
        {
            tracing::warn!(%error, "failed to save user code words");
        }
        if self.words_dirty {
            let words_path = Self::words_path(&path);
            match self.save_words_to(&words_path) {
                Ok(()) => {
                    tracing::info!(path = %words_path.display(), entries = self.words.len(), "user words saved")
                }
                Err(error) => {
                    tracing::warn!(path = %words_path.display(), %error, "failed to save user words")
                }
            }
        }
        if self.english_dirty {
            let english_path = Self::english_path(&path);
            match self.save_english_to(&english_path) {
                Ok(()) => {
                    tracing::info!(path = %english_path.display(), entries = self.english.len(), "user English words saved")
                }
                Err(error) => {
                    tracing::warn!(path = %english_path.display(), %error, "failed to save user English words")
                }
            }
        }
        if self.ngram_dirty {
            let ngram_path = Self::ngram_path(&path);
            match self.save_ngram_to(&ngram_path) {
                Ok(()) => {
                    tracing::info!(path = %ngram_path.display(), transitions = self.ngram.transition_count(), "user n-gram saved")
                }
                Err(error) => {
                    tracing::warn!(path = %ngram_path.display(), %error, "failed to save user n-gram")
                }
            }
        }
        if self.choices_dirty {
            let choices_path = Self::choices_path(&path);
            match self.save_choices_to(&choices_path) {
                Ok(()) => {
                    tracing::info!(path = %choices_path.display(), entries = self.choice_count(), "input choices saved")
                }
                Err(error) => {
                    tracing::warn!(path = %choices_path.display(), %error, "failed to save input choices")
                }
            }
        }
        if self.demoted_dirty {
            let demoted_path = Self::demoted_path(&path);
            match self.save_demoted_to(&demoted_path) {
                Ok(()) => {
                    tracing::info!(path = %demoted_path.display(), entries = self.demoted_count(), "demoted words saved")
                }
                Err(error) => {
                    tracing::warn!(path = %demoted_path.display(), %error, "failed to save demoted words")
                }
            }
        }
        if self.cloud_blocked_dirty {
            let cloud_blocked_path = Self::cloud_blocked_path(&path);
            match self.save_cloud_blocked_to(&cloud_blocked_path) {
                Ok(()) => {
                    tracing::info!(
                        path = %cloud_blocked_path.display(),
                        entries = self.cloud_blocked_count(),
                        "cloud blocked words saved"
                    )
                }
                Err(error) => {
                    tracing::warn!(
                        path = %cloud_blocked_path.display(),
                        %error,
                        "failed to save cloud blocked words"
                    )
                }
            }
        }
        if self.typos_dirty {
            let typos_path = Self::typos_path(&path);
            match self.save_typos_to(&typos_path) {
                Ok(()) => {
                    tracing::info!(path = %typos_path.display(), entries = self.typo_count_total(), "user typos saved")
                }
                Err(error) => {
                    tracing::warn!(path = %typos_path.display(), %error, "failed to save user typos")
                }
            }
        }
        // 有没存上的就不更新基线：基线说「已同步」而磁盘上没有，下次同步会当成对方删的
        if !self.has_unsaved() {
            self.capture_sync();
        }
    }

    fn refresh(&mut self) -> bool {
        self.sync_from_disk()
    }
}
