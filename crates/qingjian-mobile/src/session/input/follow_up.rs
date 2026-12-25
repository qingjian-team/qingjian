//! 上屏之后接着给的东西：云联想、补全、联系人信息、下一词联想与撤销条。

use std::time::Instant;

use qingjian_core::{CandidateList, CloudWord, calculation_completions, email_completions};

use crate::session::DisplayCandidate;
use crate::session::input::FOLLOW_UP_COUNT;
use crate::session::input::InputSession;
use crate::session::input::tail_chars;

impl InputSession {
    /// 当前是否开启了自动云联想且正在组句（供宿主按需启动 100ms 轮询）。
    pub fn prediction_active(&self) -> bool {
        !self.tools_open
            && self.engine.prediction_enabled()
            && self.engine.prediction_policy().automatic
            && !self.engine.composition().is_empty()
            && self.kana.is_none()
    }

    /// 丢弃当前就绪的晚到云联想结果（用户已在操作候选条/已滚动/已展开时不挪动候选，issue #1330）。
    pub fn discard_prediction(&mut self) {
        self.engine.poll_glosses();
        if self.tools_open || !self.engine.prediction_enabled() {
            return;
        }
        let _ = self.engine.poll_prediction();
    }

    /// 轮询云联想结果并插入候选条（在本地首选之后），有新结果返回 true。
    pub fn poll_prediction(&mut self) -> bool {
        self.engine.poll_glosses();
        if self.tools_open || !self.engine.prediction_enabled() {
            return false;
        }
        let Some(prediction) = self.engine.poll_prediction() else {
            return false;
        };
        if self.engine.composition().is_empty() || self.kana.is_some() {
            return false;
        }
        let local = &self.raw_candidates.items;
        let fresh = |text: &str| !local.iter().any(|candidate| candidate.text == text);
        let sentence = prediction
            .sentence
            .filter(|text| !text.is_empty() && fresh(text) && self.sentence_at.is_none());
        let mut words = CandidateList {
            items: prediction
                .words
                .into_iter()
                .filter(|word| fresh(&word.text) && sentence.as_deref() != Some(&word.text))
                .map(CloudWord::into_candidate)
                .collect(),
        };
        if sentence.is_none() && words.items.is_empty() {
            return false;
        }
        self.engine.annotate(&mut words);
        let start = usize::from(!self.raw_candidates.items.is_empty());
        let mut at = start;
        if let Some(text) = sentence {
            let candidate = CloudWord {
                text,
                ..CloudWord::default()
            }
            .into_candidate();
            self.raw_candidates.items.insert(at, candidate);
            self.sentence_at = Some(at);
            at += 1;
        }
        for word in words.items {
            self.raw_candidates.items.insert(at, word);
            at += 1;
        }
        self.annotated += at - start;
        if !self.engine.question_mode() && at > start {
            self.cloud_inserted = Some((Instant::now(), start..at));
        }
        self.rebuild_display_candidates();
        true
    }

    /// 删除键上滑清空光标前文字后，在候选条放一个「撤销」按钮，点击原样放回。
    pub fn offer_undo_clear(&mut self, text: &str) {
        self.offer_undo_clear_anchored(text, "");
    }

    /// 删除键手势删除（上滑清空 / 下滑删整行 / 左拖删词）后挂「撤销」按钮，
    /// 并记住删除后光标前的文字尾巴，防止 `complete()` 立刻把非空文本框上的「撤销」清掉。
    pub fn offer_undo_clear_anchored(&mut self, text: &str, remaining_before_cursor: &str) {
        if text.is_empty() || self.is_composing() {
            return;
        }
        self.dismiss_offers();
        self.display_candidates = vec![DisplayCandidate::plain("撤销")];
        self.offer_items = vec![(0, text.to_owned())];
        self.undo_active = true;
        self.undo_anchor = Some(tail_chars(remaining_before_cursor, 64).to_owned());
    }

    /// 若当前挂着「撤销」条则主动收起，返回候选条是否有变化。
    pub fn dismiss_undo(&mut self) -> bool {
        if !self.undo_active {
            return false;
        }
        self.dismiss_offers();
        true
    }

    /// 非组句态按光标前文字提供邮箱后缀或算式结果补全；若候选条内容有变化返回 true。
    pub fn complete(&mut self, before_cursor: &str) -> bool {
        if self.is_composing() || self.kana.is_some() {
            return false;
        }
        if self.undo_active {
            let tail = tail_chars(before_cursor, 64);
            let matches_anchor = match self.undo_anchor.as_deref() {
                Some("") => before_cursor.is_empty(),
                Some(anchor) => {
                    tail == anchor || (anchor.ends_with('\n') && (tail.is_empty() || tail == "\n"))
                }
                None => before_cursor.is_empty(),
            };
            if matches_anchor {
                return false;
            }
        }
        if let Some(name) = self.after_contact.as_deref() {
            if before_cursor.ends_with(name) {
                return false;
            }
            self.after_contact = None;
        }
        let mut cleared_follow_ups = false;
        if let Some(committed) = self.after_commit.as_deref() {
            if before_cursor.ends_with(committed) {
                return false;
            }
            self.after_commit = None;
            if !self.follow_up_words.is_empty() {
                self.follow_up_words.clear();
                cleared_follow_ups = true;
            }
        } else if !self.follow_up_words.is_empty() {
            self.follow_up_words.clear();
            cleared_follow_ups = true;
        }
        let mut next_display = Vec::new();
        let mut next_offers = Vec::new();
        for c in email_completions(before_cursor) {
            next_display.push(DisplayCandidate::plain(c.domain));
            next_offers.push((0usize, c.insert));
        }
        for c in calculation_completions(before_cursor) {
            next_display.push(DisplayCandidate::plain(c.label));
            next_offers.push((c.replace, c.insert));
        }
        if next_offers.is_empty()
            && self.offer_items.is_empty()
            && !self.undo_active
            && !cleared_follow_ups
        {
            return false;
        }
        let changed = self.offer_items != next_offers || self.undo_active || cleared_follow_ups;
        self.undo_active = false;
        self.undo_anchor = None;
        self.offer_items = next_offers;
        self.display_candidates = next_display;
        changed
    }

    pub(in crate::session::input) fn offer_contact_details(&mut self, name: &str) -> bool {
        if !self.contact_details || name.is_empty() || !self.engine.composition().is_empty() {
            return false;
        }
        let details = self.engine.contact_details(name).to_vec();
        if details.is_empty() {
            return false;
        }
        self.display_candidates = details
            .iter()
            .cloned()
            .map(DisplayCandidate::plain)
            .collect();
        self.offer_items = details.into_iter().map(|d| (0usize, d)).collect();
        self.undo_active = false;
        self.undo_anchor = None;
        self.after_contact = Some(name.to_owned());
        true
    }

    pub(in crate::session::input) fn offer_follow_ups(&mut self, committed: &str) {
        if !self.follow_ups_enabled
            || self.tools_open
            || self.kana.is_some()
            || !self.chinese_mode()
            || committed.is_empty()
            || !self.engine.composition().is_empty()
        {
            return;
        }
        let mut words = self.engine.follow_ups(FOLLOW_UP_COUNT);
        if !self.plain_punctuation
            && let Some(mark) = self.engine.follow_up_question_mark()
        {
            words.insert(0, mark.to_owned());
            words.truncate(FOLLOW_UP_COUNT);
        }
        if words.is_empty() {
            return;
        }
        self.display_candidates = words.iter().cloned().map(DisplayCandidate::plain).collect();
        self.follow_up_words = words;
        self.after_commit = Some(committed.to_owned());
    }

    /// 收起不在组句时出的候选：联想、补全、联系人号码、撤销。
    pub(crate) fn dismiss_offers(&mut self) {
        let had = !self.follow_up_words.is_empty() || !self.offer_items.is_empty();
        self.follow_up_words.clear();
        self.offer_items.clear();
        self.undo_active = false;
        self.undo_anchor = None;
        self.after_contact = None;
        self.after_commit = None;
        self.backspace_started_composing = false;
        self.preedit_at_press = None;
        if had && self.raw_candidates.items.is_empty() {
            self.display_candidates.clear();
        }
    }

    pub(in crate::session::input) fn request_prediction(&mut self) {
        self.sentence_at = None;
        if self.tools_open
            || !self.engine.prediction_enabled()
            || !self.engine.prediction_policy().automatic
        {
            return;
        }
        if self.engine.composition().is_empty() {
            self.engine.cancel_composition_prediction();
            self.surrounding = None;
            return;
        }
        self.engine
            .request_prediction(self.surrounding.clone(), &self.raw_candidates.items);
    }
}
