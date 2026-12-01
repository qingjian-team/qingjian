//! 五笔词内联想的异步上屏状态。

mod word;

use std::time::{Duration, Instant};

use qingjian_core::{Candidate, CandidateKind, CandidateList};
use qingjian_platform::protocol::Frame;
use qingjian_platform::protocol::{ASSOCIATION_SINCE, SessionId, frame::AssociationIntent};

pub(in crate::dispatch) use self::word::AssociationWord;
use super::Composed;
use crate::dispatch::Router;

const LIMIT: usize = 45;
const TIMEOUT: Duration = Duration::from_secs(20);
const FOLLOW_UP_TIMEOUT: Duration = Duration::from_secs(5);

pub(in crate::dispatch) struct PendingAssociation {
    pub(super) request: u64,

    pub(in crate::dispatch) anchor: Option<u64>,

    session: SessionId,

    words: Vec<AssociationWord>,

    break_chain: bool,

    started: Instant,
}

impl Router {
    /// 返回 false 时沿用原有的接续词路径。
    pub(super) fn offer_word_association(&mut self, committed: &str) -> bool {
        if self.focused_dll_protocol() < ASSOCIATION_SINCE {
            return false;
        }
        if !self.config.wubi_follow_ups
            || self.english
            || self.vietnamese_mode
            || self.engine.is_phonetic()
            || !self
                .engine
                .code_scheme()
                .is_some_and(|scheme| scheme.key == "wubi")
            || self.panel_open()
        {
            return true;
        }
        let completions = self.engine.code_completions_after_commit(committed, LIMIT);
        if completions.is_empty() {
            return false;
        }
        let follow_ups = self
            .engine
            .follow_ups_after_commit(committed, self.config.page_size.min(9));
        let words = self.association_words(follow_ups, completions);
        self.prepare_association(None, words, false);
        true
    }

    fn association_words(
        &self,
        follow_ups: Vec<String>,
        completions: Vec<qingjian_core::engine::CodeCompletion>,
    ) -> Vec<AssociationWord> {
        let first_page_follow_ups = if completions.is_empty() {
            follow_ups.len()
        } else {
            self.config.page_size.min(9).saturating_sub(1).max(1)
        };
        let mut follow_ups = follow_ups.into_iter();
        let mut words: Vec<_> = follow_ups
            .by_ref()
            .take(first_page_follow_ups)
            .map(AssociationWord::FollowUp)
            .collect();
        let mut completions = completions.into_iter();
        if let Some(completion) = completions.next() {
            words.push(AssociationWord::Completion(completion));
        }
        words.extend(follow_ups.map(AssociationWord::FollowUp));
        words.extend(completions.map(AssociationWord::Completion));
        words.truncate(LIMIT);
        words
    }

    fn prepare_association(
        &mut self,
        anchor: Option<u64>,
        words: Vec<AssociationWord>,
        break_chain: bool,
    ) {
        let Some(session) = self.focused else {
            return;
        };
        self.association_seq = self.association_seq.wrapping_add(1).max(1);
        self.pending_association = Some(PendingAssociation {
            request: self.association_seq,
            anchor,
            session,
            words,
            break_chain,
            started: Instant::now(),
        });
    }

    pub(in crate::dispatch) fn association_intent(&self) -> Option<AssociationIntent> {
        self.pending_association
            .as_ref()
            .map(|pending| AssociationIntent {
                request: pending.request,
                anchor: pending.anchor,
            })
    }

    pub(in crate::dispatch) fn association_remaining(&self) -> Option<Duration> {
        self.pending_association
            .as_ref()
            .map(|pending| TIMEOUT.saturating_sub(pending.started.elapsed()))
    }

    pub(in crate::dispatch) fn expire_pending_association(&mut self) {
        if self
            .association_remaining()
            .is_some_and(|remaining| remaining.is_zero())
        {
            self.pending_association = None;
            self.engine.break_chain();
        }
    }

    pub(in crate::dispatch) fn finish_association(
        &mut self,
        session: SessionId,
        request: u64,
        anchored: bool,
    ) {
        let Some(pending) = self.pending_association.take() else {
            return;
        };
        if pending.session != session || pending.request != request {
            self.pending_association = Some(pending);
            return;
        }
        if self.focused != Some(session)
            || pending.started.elapsed() >= TIMEOUT
            || !self.config.wubi_follow_ups
            || self.english
            || self.vietnamese_mode
            || self.engine.is_private()
            || self.engine.is_phonetic()
            || self.panel_open()
            || !self
                .engine
                .code_scheme()
                .is_some_and(|scheme| scheme.key == "wubi")
        {
            self.engine.break_chain();
            return;
        }
        if !anchored {
            // 宿主无法确认原词位置时仍保留旧版接续词，不尝试追加补全后缀。
            let words: Vec<_> = pending
                .words
                .into_iter()
                .filter_map(|word| match word {
                    AssociationWord::FollowUp(word) if pending.anchor.is_none() => Some(word),
                    _ => None,
                })
                .collect();
            if words.is_empty() {
                self.engine.break_chain();
            } else {
                self.composed = Some(Composed::FollowUps {
                    words,
                    expires_at: Instant::now() + FOLLOW_UP_TIMEOUT,
                });
            }
            return;
        }
        if pending.break_chain {
            self.engine.break_chain();
        }
        if !pending.words.is_empty() {
            let timeout = association_timeout(&pending.words);
            self.composed = Some(Composed::WordAssociation {
                words: pending.words,
                anchor: request,
                view: request,
                page: 0,
                expires_at: Instant::now() + timeout,
            });
        }
    }

    pub(in crate::dispatch) fn select_word_association(&mut self, offset: usize) -> Option<String> {
        let Some(Composed::WordAssociation {
            words,
            anchor,
            page,
            ..
        }) = &self.composed
        else {
            return None;
        };
        let page_size = self.config.page_size.min(9);
        if offset >= page_size {
            return None;
        }
        let item = words.get(page * page_size + offset)?.clone();
        let anchor = *anchor;
        let (text, next, break_chain) = match item {
            AssociationWord::Completion(item) => (
                item.suffix,
                self.association_words(
                    Vec::new(),
                    self.engine.code_completions(&item.source_suffix, LIMIT),
                ),
                true,
            ),
            AssociationWord::FollowUp(word) => {
                let text = self.engine.commit_follow_up(&word);
                let follow_ups = self
                    .engine
                    .follow_ups_after_commit(&text, self.config.page_size.min(9));
                let completions = self.engine.code_completions(&word, LIMIT);
                (text, self.association_words(follow_ups, completions), false)
            }
        };
        self.prepare_association(Some(anchor), next, break_chain);
        self.composed = None;
        Some(text)
    }

    pub(super) fn word_association_frame(
        &self,
        words: &[AssociationWord],
        page: usize,
        batch: u64,
    ) -> Frame {
        let page_size = self.config.page_size.min(9);
        let items = words
            .iter()
            .skip(page * page_size)
            .take(page_size)
            .map(|word| Candidate {
                text: match word {
                    AssociationWord::FollowUp(text) => text.clone(),
                    AssociationWord::Completion(item) => item.text.clone(),
                },
                kind: CandidateKind::Code,
                syllables: Vec::new(),
                reading: None,
                translation: None,
                aux_code: match word {
                    AssociationWord::FollowUp(_) => None,
                    AssociationWord::Completion(item) => Some(item.code.clone()),
                },
            })
            .collect();
        Frame {
            candidates: CandidateList { items },
            highlight: 0,
            page,
            page_count: words.len().div_ceil(page_size),
            layout: self.config.layout,
            appearance: self.config.appearance,
            aux_code_show: true,
            association_batch: Some(batch),
            ..Frame::default()
        }
    }

    pub(in crate::dispatch) fn page_word_association(&mut self, step: isize) -> bool {
        let Some(Composed::WordAssociation {
            words,
            page,
            view,
            expires_at,
            ..
        }) = &mut self.composed
        else {
            return false;
        };
        let pages = words.len().div_ceil(self.config.page_size.min(9));
        let next = (*page as isize + step).clamp(0, pages.saturating_sub(1) as isize) as usize;
        if next != *page {
            self.association_seq = self.association_seq.wrapping_add(1).max(1);
            *view = self.association_seq;
            *page = next;
            *expires_at = Instant::now() + association_timeout(words);
        }
        true
    }
}

fn association_timeout(words: &[AssociationWord]) -> Duration {
    if words
        .iter()
        .any(|word| matches!(word, AssociationWord::FollowUp(_)))
    {
        FOLLOW_UP_TIMEOUT
    } else {
        TIMEOUT
    }
}
