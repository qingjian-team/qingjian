//! 撤销一次输入习惯导入：只退回导入带来的次数、日期与新条目，导入之后又学到的留着。

use qingjian_core::sentence::WordTransitions;

use crate::frequency_learner::FrequencyLearner;
use crate::frequency_learner::decay::Decay;

/// 导入给一条带日期的计数带来的变化。
#[derive(Debug, Clone)]
struct CountGain {
    more: u32,

    /// 导入前的最近使用日；本机原来没有这一条时为 `None`。
    day_before: Option<u64>,

    day_after: u64,
}

impl CountGain {
    /// 没有变化时为 `None`。
    fn between(ours: Option<&Decay>, incoming: &Decay) -> Option<Self> {
        let day = ours.map_or(0, |ours| ours.last_used);
        let more = incoming
            .count
            .saturating_sub(ours.map_or(0, |ours| ours.count));
        if more == 0 && incoming.last_used <= day {
            return None;
        }
        Some(Self {
            more,
            day_before: ours.map(|ours| ours.last_used),
            day_after: day.max(incoming.last_used),
        })
    }

    /// 退回去；次数退到零（这一条该删掉）时返回 `false`。
    fn take_back(&self, entry: &mut Decay) -> bool {
        entry.unrecord(self.more);
        if entry.last_used == self.day_after
            && let Some(day) = self.day_before
        {
            entry.last_used = day;
        }
        entry.count > 0
    }
}

/// 导入新加的一个自造词；`count_before` 是导入前这个词的次数，撤销时比它多就是导入之后又用过。
#[derive(Debug, Clone)]
struct AddedWord {
    /// 形码自造词的方案；拼音自造词为 `None`。
    scheme: Option<String>,

    text: String,

    /// 读音或编码。
    keys: String,

    count_before: u32,
}

#[derive(Debug, Clone)]
struct EnglishGain {
    lower: String,

    gain: CountGain,

    /// 导入换掉的写法：(原来的, 换成的)。
    spelling: Option<(String, String)>,
}

#[derive(Debug, Clone)]
struct DemotionGain {
    input: String,

    text: String,

    more: u32,

    day_before: Option<u64>,

    day_after: Option<u64>,
}

/// 一次导入改了什么，撤销时照着退回。
#[derive(Debug, Clone, Default)]
pub struct ImportHabitsDelta {
    counts: Vec<(String, CountGain)>,

    added_words: Vec<AddedWord>,

    /// 导入前是系统自动造的词，导入后转成了用户词。
    promoted: Vec<String>,

    transitions: WordTransitions,

    choices: Vec<(String, String, u32)>,

    english: Vec<EnglishGain>,

    typos: Vec<(String, String, CountGain)>,

    demotions: Vec<DemotionGain>,

    cloud_blocked: Vec<String>,
}

impl FrequencyLearner {
    /// 合并 `incoming` 会带来的变化；要在合并之前算。
    pub(super) fn import_delta(&self, incoming: &Self) -> ImportHabitsDelta {
        let count_before = |text: &str| self.counts.get(text).map_or(0, |entry| entry.count);
        let mut delta = ImportHabitsDelta {
            transitions: self.ngram.gains_from(&incoming.ngram),
            cloud_blocked: incoming
                .cloud_blocked
                .difference(&self.cloud_blocked)
                .cloned()
                .collect(),
            ..ImportHabitsDelta::default()
        };
        for (text, entry) in &incoming.counts {
            if let Some(gain) = CountGain::between(self.counts.get(text), entry) {
                delta.counts.push((text.clone(), gain));
            }
        }
        for (text, pinyin) in &incoming.words {
            if !self.words.contains_key(text) {
                delta.added_words.push(AddedWord {
                    scheme: None,
                    text: text.clone(),
                    keys: pinyin.clone(),
                    count_before: count_before(text),
                });
            } else if self.auto_words.contains(text) && !incoming.auto_words.contains(text) {
                delta.promoted.push(text.clone());
            }
        }
        for (scheme, text, code) in incoming.code_words.iter() {
            if self.code_words.get(scheme, text).is_none() {
                delta.added_words.push(AddedWord {
                    scheme: Some(scheme.to_owned()),
                    text: text.to_owned(),
                    keys: code.to_owned(),
                    count_before: count_before(text),
                });
            }
        }
        for (input, texts) in &incoming.choices {
            let ours = self.choices.get(input);
            for (text, &count) in texts {
                let before = ours.and_then(|texts| texts.get(text)).copied().unwrap_or(0);
                if count > before {
                    delta
                        .choices
                        .push((input.clone(), text.clone(), count - before));
                }
            }
        }
        for (lower, (word, entry)) in &incoming.english {
            let ours = self.english.get(lower);
            if let Some(gain) = CountGain::between(ours.map(|(_, entry)| entry), entry) {
                let spelling = ours
                    .filter(|(ours, before)| entry.last_used > before.last_used && ours != word)
                    .map(|(ours, _)| (ours.clone(), word.clone()));
                delta.english.push(EnglishGain {
                    lower: lower.clone(),
                    gain,
                    spelling,
                });
            }
        }
        for (typed, intended) in &incoming.typos {
            let ours = self.typos.get(typed);
            for (syllable, entry) in intended {
                let before = ours.and_then(|intended| intended.get(syllable));
                if let Some(gain) = CountGain::between(before, entry) {
                    delta.typos.push((typed.clone(), syllable.clone(), gain));
                }
            }
        }
        for (input, texts) in &incoming.demoted {
            let ours = self.demoted.get(input);
            for (text, &count) in texts {
                let key = (input.clone(), text.clone());
                let before = ours.and_then(|texts| texts.get(text)).copied().unwrap_or(0);
                let day_before = self.demoted_days.get(&key).copied();
                let day_after = day_before.max(incoming.demoted_days.get(&key).copied());
                if count > before || day_after != day_before {
                    delta.demotions.push(DemotionGain {
                        input: key.0,
                        text: key.1,
                        more: count.saturating_sub(before),
                        day_before,
                        day_after,
                    });
                }
            }
        }
        delta
    }

    /// 撤销一次 `.qjz` 导入。导入之后用过的条目减去导入的次数留下，没用过的回到导入前。
    /// 调用方撤销后可调用 `flush()` 落盘。
    pub fn undo_import(&mut self, delta: &ImportHabitsDelta) {
        for (text, gain) in &delta.counts {
            if let Some(entry) = self.counts.get_mut(text) {
                if !gain.take_back(entry) {
                    self.counts.remove(text);
                }
                self.dirty = true;
            }
        }
        for added in &delta.added_words {
            let used = self
                .counts
                .get(&added.text)
                .is_some_and(|entry| entry.count > added.count_before);
            if used {
                continue;
            }
            match &added.scheme {
                Some(scheme) => {
                    if self.code_words.get(scheme, &added.text) == Some(added.keys.as_str()) {
                        self.code_words.remove(scheme, &added.text);
                    }
                }
                None => {
                    if self.words.get(&added.text) == Some(&added.keys) {
                        self.words.remove(&added.text);
                        self.auto_words.remove(&added.text);
                        self.words_dirty = true;
                    }
                }
            }
        }
        for text in &delta.promoted {
            if self.words.contains_key(text) {
                self.auto_words.insert(text.clone());
                self.words_dirty = true;
            }
        }
        if self.words_dirty {
            self.rebuild_words();
        }
        if !delta.transitions.is_empty() {
            self.ngram.take_back(&delta.transitions);
            self.ngram_dirty = true;
        }
        for (input, text, more) in &delta.choices {
            let Some(texts) = self.choices.get_mut(input) else {
                continue;
            };
            if let Some(count) = texts.get_mut(text) {
                *count = count.saturating_sub(*more);
                if *count == 0 {
                    texts.remove(text);
                }
                self.choices_dirty = true;
            }
            if texts.is_empty() {
                self.choices.remove(input);
            }
        }
        for EnglishGain {
            lower,
            gain,
            spelling,
        } in &delta.english
        {
            let Some((word, entry)) = self.english.get_mut(lower) else {
                continue;
            };
            if let Some((before, after)) = spelling
                && word == after
            {
                word.clone_from(before);
            }
            if !gain.take_back(entry) {
                self.english.remove(lower);
            }
            self.english_dirty = true;
        }
        if self.english_dirty {
            self.rebuild_english();
        }
        for (typed, syllable, gain) in &delta.typos {
            let Some(intended) = self.typos.get_mut(typed) else {
                continue;
            };
            if let Some(entry) = intended.get_mut(syllable) {
                if !gain.take_back(entry) {
                    intended.remove(syllable);
                }
                self.typos_dirty = true;
            }
            if intended.is_empty() {
                self.typos.remove(typed);
            }
        }
        for gain in &delta.demotions {
            self.take_back_demotion(gain);
        }
        for text in &delta.cloud_blocked {
            self.unblock_cloud(text);
        }
    }

    fn take_back_demotion(&mut self, gain: &DemotionGain) {
        let Some(texts) = self.demoted.get_mut(&gain.input) else {
            return;
        };
        let Some(count) = texts.get_mut(&gain.text) else {
            return;
        };
        *count = count.saturating_sub(gain.more);
        let gone = *count == 0;
        if gone {
            texts.remove(&gain.text);
            if texts.is_empty() {
                self.demoted.remove(&gain.input);
            }
        }
        let key = (gain.input.clone(), gain.text.clone());
        match gain.day_before {
            _ if gone => {
                self.demoted_days.remove(&key);
            }
            Some(day) if self.demoted_days.get(&key).copied() == gain.day_after => {
                self.demoted_days.insert(key, day);
            }
            _ => {}
        }
        self.demoted_dirty = true;
    }
}
