//! 清空内存里的学习表：整套清，或只清一张；没落盘的改动一并丢掉，不写磁盘。

use super::FrequencyLearner;

impl FrequencyLearner {
    pub(super) fn clear_memory(&mut self) {
        self.clear_counts();
        self.clear_words();
        self.code_words.clear();
        self.clear_ngram();
        self.clear_choices();
        self.clear_english();
        self.clear_typos();
        self.clear_demoted();
        self.clear_cloud_blocked();
    }

    pub(super) fn clear_counts(&mut self) {
        self.counts.clear();
        self.dirty = false;
    }

    pub(super) fn clear_words(&mut self) {
        self.words.clear();
        self.auto_words.clear();
        self.user_dictionary = None;
        self.words_dirty = false;
    }

    pub(super) fn clear_ngram(&mut self) {
        self.ngram.clear();
        self.ngram_dirty = false;
    }

    pub(super) fn clear_choices(&mut self) {
        self.choices.clear();
        self.choices_dirty = false;
    }

    pub(super) fn clear_english(&mut self) {
        self.english.clear();
        self.english_list = None;
        self.english_dirty = false;
    }

    pub(super) fn clear_typos(&mut self) {
        self.typos.clear();
        self.typos_dirty = false;
    }

    pub(super) fn clear_demoted(&mut self) {
        self.demoted.clear();
        self.demoted_days.clear();
        self.demoted_dirty = false;
    }

    pub(super) fn clear_cloud_blocked(&mut self) {
        self.cloud_blocked.clear();
        self.cloud_blocked_days.clear();
        self.cloud_blocked_dirty = false;
    }
}
