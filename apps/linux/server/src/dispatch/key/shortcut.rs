//! 组句中「修饰键 + 数字」的快捷键：上屏译词。与 macOS 壳对齐。

use qingjian_core::{Candidate, CandidateList};
use qingjian_platform::protocol::KeyModifiers;

use super::Effect;
use crate::dispatch::Router;

impl Router {
    /// 配到哪组就上屏第一 / 第二个译词；哪组都不是返回 `None`，按普通键处理。
    pub(super) fn apply_digit_shortcut(
        &mut self,
        digit: usize,
        chord: KeyModifiers,
    ) -> Option<Effect> {
        if chord == KeyModifiers::default() {
            return None;
        }
        let (first, second) = self.config.translation_keys;
        let effect = if chord == first {
            self.commit_translation_on_page(digit, 0)
        } else if chord == second {
            self.commit_translation_on_page(digit, 1)
        } else {
            return None;
        };
        Some(effect)
    }

    /// v 模式里用 `Ctrl + 数字` 选当前页第 `digit` 个候选：v 模式下数字进算式，
    /// 不能拿数字选词。只认不带 Shift/Alt/Win 的 Ctrl，平时的 `Ctrl + 数字` 仍是上屏译词。
    pub(super) fn apply_expression_digit_select(
        &mut self,
        digit: usize,
        chord: KeyModifiers,
    ) -> Option<Effect> {
        if !self.composing() || !self.engine.expression_mode() {
            return None;
        }
        let plain_ctrl = KeyModifiers {
            ctrl: true,
            ..KeyModifiers::default()
        };
        if chord != plain_ctrl {
            return None;
        }
        let index = self.slot_index(digit)?;
        Some(Effect::Changed(self.commit_index(index)))
    }

    /// 上屏第 `digit` 个候选的第 `sense` 条译文；没有那条译文就吞掉按键不动。
    fn commit_translation_on_page(&mut self, digit: usize, sense: usize) -> Effect {
        let Some(candidate) = self.annotated_candidate_on_page(digit) else {
            tracing::debug!(digit, "这一格没有候选");
            return Effect::Navigated;
        };
        match self.engine.commit_translation(&candidate, sense) {
            Some(text) => Effect::Changed(Some(text)),
            None => {
                tracing::debug!(digit, sense, "这个候选没有这条译文");
                Effect::Navigated
            }
        }
    }

    /// 当前页第 `digit` 个候选（1 起）。
    fn candidate_on_page(&self, digit: usize) -> Option<Candidate> {
        let page_size = self.config.page_size;
        if digit == 0 || digit > page_size {
            return None;
        }
        let page = self.highlight / page_size;
        let index = page * page_size + digit.checked_sub(1)?;
        self.layout_candidate(index)
    }

    /// 同上，补上译文（布局里存的是查询原样，译文画页时才补）。
    fn annotated_candidate_on_page(&self, digit: usize) -> Option<Candidate> {
        let candidate = self.candidate_on_page(digit)?;
        let mut list = CandidateList {
            items: vec![candidate],
        };
        self.engine.annotate(&mut list);
        list.items.pop()
    }
}
