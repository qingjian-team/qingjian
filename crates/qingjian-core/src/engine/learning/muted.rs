use qingjian_dictionary::{CodeTable, Dictionary, WordList};

use super::{Forgotten, Learner, SkippedDelta};
use crate::candidate::Candidate;
use crate::sentence::{Context, UserNgram};

/// 套在壳装配的学习器外面的一层：私密输入（密码框、浏览器无痕窗口）期间或用户关掉学习后，**写**全部吞掉、
/// **读**照常转发——排序仍按已有的个人数据算，只是不再记新的（见 [`crate::Engine::set_private`] 与
/// [`crate::Engine::set_learning`]）。撤销类写操作也一起吞：没记的，之后也不该被撤。
pub(in crate::engine) struct MutedLearner {
    inner: Box<dyn Learner>,

    /// 私密输入中。
    private: bool,

    /// 用户关掉了学习（`[general] learning = false`）。
    disabled: bool,
}

impl MutedLearner {
    pub(in crate::engine) fn new(inner: Box<dyn Learner>) -> Self {
        Self {
            inner,
            private: false,
            disabled: false,
        }
    }

    pub(in crate::engine) fn set_private(&mut self, private: bool) {
        self.private = private;
    }

    pub(in crate::engine) fn set_disabled(&mut self, disabled: bool) -> bool {
        let changed = self.disabled != disabled;
        self.disabled = disabled;
        changed
    }

    /// 两个开关任一生效就不写。
    pub(in crate::engine) fn muted(&self) -> bool {
        self.private || self.disabled
    }

    pub(in crate::engine) fn replace(&mut self, inner: Box<dyn Learner>) {
        self.inner = inner;
    }

    /// 里面那个学习器（壳的落盘 / 导入 / 删词等管理操作直接对它）。
    pub(in crate::engine) fn inner(&self) -> &dyn Learner {
        self.inner.as_ref()
    }

    pub(in crate::engine) fn inner_mut(&mut self) -> &mut dyn Learner {
        self.inner.as_mut()
    }
}

impl Learner for MutedLearner {
    fn record(&mut self, candidate: &Candidate) {
        if !self.muted() {
            self.inner.record(candidate);
        }
    }

    fn weight(&self, text: &str) -> u32 {
        self.inner.weight(text)
    }

    fn has_weights(&self) -> bool {
        self.inner.has_weights()
    }

    fn record_choice(&mut self, input: &str, reading: &str, text: &str) {
        if !self.muted() {
            self.inner.record_choice(input, reading, text);
        }
    }

    fn choice_weight(&self, input: &str, text: &str) -> u32 {
        self.inner.choice_weight(input, text)
    }

    fn has_choices_for(&self, input: &str) -> bool {
        self.inner.has_choices_for(input)
    }

    fn has_chinese_choice_for(&self, input: &str) -> bool {
        self.inner.has_chinese_choice_for(input)
    }

    fn record_raw(&mut self, input: &str) {
        if !self.muted() {
            self.inner.record_raw(input);
        }
    }

    fn raw_count(&self, input: &str) -> u32 {
        self.inner.raw_count(input)
    }

    fn unrecord(&mut self, text: &str) {
        if !self.muted() {
            self.inner.unrecord(text);
        }
    }

    fn unrecord_choice(&mut self, input: &str, reading: &str, text: &str) {
        if !self.muted() {
            self.inner.unrecord_choice(input, reading, text);
        }
    }

    fn unrecord_transition(&mut self, context: Context<'_>, word: &str, times: u32) {
        if !self.muted() {
            self.inner.unrecord_transition(context, word, times);
        }
    }

    fn learn_word(&mut self, text: &str, syllables: &[String]) {
        if !self.muted() {
            self.inner.learn_word(text, syllables);
        }
    }

    fn learn_auto_word(&mut self, text: &str, syllables: &[String]) {
        if !self.muted() {
            self.inner.learn_auto_word(text, syllables);
        }
    }

    fn is_auto_user_word(&self, text: &str) -> bool {
        self.inner.is_auto_user_word(text)
    }

    fn has_user_word(&self, text: &str) -> bool {
        self.inner.has_user_word(text)
    }

    fn penalize_skipped(&mut self, input: &str, text: &str) -> SkippedDelta {
        if !self.muted() {
            self.inner.penalize_skipped(input, text)
        } else {
            SkippedDelta::default()
        }
    }

    fn restore_skipped(&mut self, input: &str, text: &str, delta: SkippedDelta) {
        if !self.muted() {
            self.inner.restore_skipped(input, text, delta);
        }
    }

    fn user_words(&self) -> Option<&Dictionary> {
        self.inner.user_words()
    }

    fn learn_code_word(&mut self, scheme: &str, text: &str, code: &str) {
        if !self.muted() {
            self.inner.learn_code_word(scheme, text, code);
        }
    }

    fn user_code_words(&self, scheme: &str) -> Option<&CodeTable> {
        self.inner.user_code_words(scheme)
    }

    fn learn_english(&mut self, word: &str) {
        if !self.muted() {
            self.inner.learn_english(word);
        }
    }

    fn user_english(&self) -> Option<&WordList> {
        self.inner.user_english()
    }

    fn record_transition(&mut self, context: Context<'_>, word: &str, times: u32) {
        if !self.muted() {
            self.inner.record_transition(context, word, times);
        }
    }

    fn user_ngram(&self) -> Option<&UserNgram> {
        self.inner.user_ngram()
    }

    fn record_typo(&mut self, typed: &str, intended: &str) {
        if !self.muted() {
            self.inner.record_typo(typed, intended);
        }
    }

    fn unrecord_typo(&mut self, typed: &str, intended: &str) {
        if !self.muted() {
            self.inner.unrecord_typo(typed, intended);
        }
    }

    fn typo_count(&self, typed: &str, intended: &str) -> u32 {
        self.inner.typo_count(typed, intended)
    }

    // 衰减半衰期是调参配置，不是这段输入的学习，私密中照设
    fn set_decay_half_life(&mut self, days: f64) {
        self.inner.set_decay_half_life(days);
    }

    // 删词是用户在候选窗口里明确要求的管理操作，不算「这段输入的学习」，私密中照做
    fn forget(&mut self, text: &str) -> Forgotten {
        self.inner.forget(text)
    }

    fn forget_english(&mut self, word: &str) -> bool {
        self.inner.forget_english(word)
    }

    fn forget_pair(&mut self, previous: &str, word: &str) -> bool {
        self.inner.forget_pair(previous, word)
    }

    // 降权与删词一样是用户明确要求的管理操作，私密中照做
    fn demote(&mut self, input: &str, text: &str) {
        self.inner.demote(input, text);
    }

    fn undemote(&mut self, input: &str, text: &str) -> bool {
        self.inner.undemote(input, text)
    }

    fn demotion(&self, input: &str, text: &str) -> u32 {
        self.inner.demotion(input, text)
    }

    fn block_cloud(&mut self, text: &str) -> bool {
        self.inner.block_cloud(text)
    }

    fn is_cloud_blocked(&self, text: &str) -> bool {
        self.inner.is_cloud_blocked(text)
    }

    fn has_learning(&self, text: &str) -> bool {
        self.inner.has_learning(text)
    }

    fn flush(&mut self) {
        self.inner.flush();
    }

    fn finish(&mut self) {
        self.inner.finish();
    }

    fn refresh(&mut self) -> bool {
        self.inner.refresh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 只数 `record_raw` 被调了几次的桩。
    struct Counting(u32);

    impl Learner for Counting {
        fn record(&mut self, _candidate: &Candidate) {}

        fn weight(&self, _text: &str) -> u32 {
            0
        }

        fn record_raw(&mut self, _input: &str) {
            self.0 += 1;
        }

        fn raw_count(&self, _input: &str) -> u32 {
            self.0
        }
    }

    #[test]
    fn private_and_disabled_each_block_writes_but_not_reads() {
        let mut learner = MutedLearner::new(Box::new(Counting(0)));
        learner.record_raw("a");
        assert_eq!(learner.raw_count("a"), 1);

        learner.set_disabled(true);
        learner.record_raw("a");
        assert_eq!(learner.raw_count("a"), 1, "关掉学习后不再写，读照常");

        learner.set_disabled(false);
        learner.set_private(true);
        learner.record_raw("a");
        assert_eq!(learner.raw_count("a"), 1, "私密中同样不写");

        learner.set_private(false);
        learner.record_raw("a");
        assert_eq!(learner.raw_count("a"), 2, "两个开关都关了才恢复");
    }
}
