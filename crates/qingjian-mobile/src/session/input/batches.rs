//! 候选分批：引擎给的候选整份留着，界面一次只画一批（[`MAX_CANDIDATES`] 条），展开网格里按批往后翻。
//! 界面上的下标是这一批里的，取候选一律先经 [`InputSession::raw_index`] 换算。

use qingjian_core::{Candidate, CandidateList};

use crate::session::CandidateBatch;
use crate::session::input::{InputSession, MAX_CANDIDATES};

impl InputSession {
    /// 这一批第 `index` 个候选在整份候选里的下标。
    pub(in crate::session::input) fn raw_index(&self, index: usize) -> usize {
        self.batch * MAX_CANDIDATES + index
    }

    /// 这一批第 `index` 个候选。
    pub(in crate::session::input) fn shown_candidate(&self, index: usize) -> Option<&Candidate> {
        self.raw_candidates.items.get(self.raw_index(index))
    }

    /// 展开网格的分批位置；候选只有一批时为 `None`。
    pub fn candidate_batch(&self) -> Option<CandidateBatch> {
        let total = self.raw_candidates.items.len().div_ceil(MAX_CANDIDATES);
        (total > 1).then_some(CandidateBatch {
            index: self.batch,
            total,
        })
    }

    /// 展开网格换到上一批（`forward` 为假）或下一批。返回是否换了。
    pub fn turn_candidate_batch(&mut self, forward: bool) -> bool {
        let Some(batch) = self.candidate_batch() else {
            return false;
        };
        let target = match forward {
            true if batch.has_next() => batch.index + 1,
            false if batch.has_previous() => batch.index - 1,
            _ => return false,
        };
        self.show_batch(target);
        true
    }

    /// 回到第一批（收起候选网格时调用）。返回是否换了。
    pub fn reset_candidate_batch(&mut self) -> bool {
        let moved = self.batch > 0;
        if moved {
            self.show_batch(0);
        }
        moved
    }

    /// 画第 `batch` 批：没标过译文的先标上。
    pub(in crate::session::input) fn show_batch(&mut self, batch: usize) {
        self.batch = batch;
        self.last_noted_indices.clear();
        let items = &mut self.raw_candidates.items;
        let end = items.len().min((batch + 1) * MAX_CANDIDATES);
        // 每条只标一次：再标会把已转成繁体的注释再转一遍
        if end > self.annotated {
            let rest = items.split_off(end);
            let mut fresh = CandidateList {
                items: items.split_off(self.annotated),
            };
            self.engine.annotate(&mut fresh);
            items.append(&mut fresh.items);
            items.extend(rest);
            self.annotated = end;
        }
        self.rebuild_display_candidates();
    }
}

#[cfg(test)]
mod tests {
    use qingjian_core::Engine;
    use qingjian_dictionary::Dictionary;

    use super::*;

    #[test]
    fn the_cloud_sentence_slot_belongs_to_the_first_batch_only() {
        let lines: String = (0..130u32)
            .map(|i| {
                let ch = char::from_u32(0x4E00 + i).unwrap();
                format!("{ch}\tbi\t{}\n", 200 - i)
            })
            .collect();
        let mut session = InputSession::new(Engine::new(Dictionary::parse(&lines).unwrap()));
        let _ = session.push_letter('b', false);
        let _ = session.push_letter('i', false);
        session.sentence_at = Some(1);
        let cloud = Some(("删除", "不再推荐"));
        assert_eq!(session.candidate_action_label(1), cloud);
        assert!(session.turn_candidate_batch(true));
        assert_ne!(session.candidate_action_label(1), cloud);
    }
}
