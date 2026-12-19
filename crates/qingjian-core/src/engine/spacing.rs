//! 自动空格（`[general] auto_space`）的上下文：光标前一个字符是什么，接下来交给应用的文本前面要不要补空格。
//! 上屏译词（[`Engine::word_space_before`]）与连续选英文词（[`Engine::english_space_before`]）
//! 各有一条不看开关的词间空格。

use super::Engine;
use crate::spacing::{needs_english_space, needs_space, needs_word_space, word_boundary_before};

impl Engine {
    /// 壳把 `next` 交给应用之前调（上屏候选、原样上屏、直通字符都算）。与上文是中西文交界时把补的空格记成一次直通
    /// （退格撤销按它计数）并返回 true，壳在 `next` 前面插一个空格；没开自动空格、不知道上文时返回 false。
    pub fn auto_space_before(&mut self, next: &str) -> bool {
        let Some(first) = next.chars().next() else {
            return false;
        };
        if !self.auto_space
            || !self
                .previous_char()
                .is_some_and(|prev| needs_space(prev, first))
        {
            return false;
        }
        self.note_passthrough(' ');
        true
    }

    /// 壳在没组句时收到方向键 / Home / End 并把它交给应用：插入符已挪走，刚上屏的字不再是光标前的字，
    /// 之后的自动空格不能拿它当上文（否则挪到中文字后面打的西文会被误判）。
    pub fn caret_moved(&mut self) {
        self.recent_commits.clear();
    }

    /// 上屏译词前调：译词与上文都是西文这类用空格分词的文字时（见 [`needs_word_space`]）补一个空格，
    /// 不看自动空格开没开（`hola` 接着上屏 `mundo` 得 `hola mundo`）。补了就记成一次直通并返回 true。
    pub(super) fn word_space_before(&mut self, next: &str) -> bool {
        let Some(first) = next.chars().next() else {
            return false;
        };
        if !self
            .previous_char()
            .is_some_and(|prev| needs_word_space(prev, first))
        {
            return false;
        }
        self.note_passthrough(' ');
        true
    }

    /// 连续选英文词前调：紧挨着的上一次也是选词上屏、且末字与 `next` 首字都是西文词字符时
    /// （见 [`needs_english_space`]）补一个空格，不看自动空格开没开（`very` 接着选 `busy` 得 `very busy`）。
    /// 直通字符（`.`、数字、`Shift+字母`）、标点、原样上屏与焦点离开后都不补，避免 `github. com` / `3 px`。
    pub(super) fn english_space_before(&mut self, next: &str) -> bool {
        let Some(first) = next.chars().next() else {
            return false;
        };
        if !self
            .previous_candidate_char()
            .is_some_and(|prev| needs_english_space(prev, first))
        {
            return false;
        }
        self.note_passthrough(' ');
        true
    }

    /// 最近一条没被退格删掉的上屏若来自选词，返回它的西文末字；直通字符、标点、删了一半或没记录时返回 `None`。
    ///
    /// 壳送来应用光标前文（`rescoring_before`）且没有尚未落地的暂留选词时，以前文核对：
    /// Windows TSF 不拦截组句外的空格 / 回车 / 退格 / Shift 大写，前文末尾若不再是某个已选英文词
    /// （如 `"very "`、`"C"`、`""`、`"very\r\n"`），不再误补空格；退格删回前一个已选英文词（`"very"`）时仍可续补。
    fn previous_candidate_char(&self) -> Option<char> {
        if self.held.is_empty()
            && let Some(before) = self.rescoring_before.as_deref()
        {
            let mut first_live = true;
            for commit in self.recent_commits.iter().rev() {
                if commit.is_erased() {
                    continue;
                }
                if commit.erased > 0 {
                    return None;
                }
                if let Some(word) = commit.english_tail.as_deref()
                    && before.ends_with(word)
                    && (first_live || word_boundary_before(before, word))
                {
                    return word.chars().last();
                }
                if first_live
                    && commit.english_tail.is_none()
                    && !commit.text.is_empty()
                    && before.ends_with(&commit.text)
                {
                    return None;
                }
                first_live = false;
            }
            return None;
        }
        for commit in self.recent_commits.iter().rev() {
            match commit.erased {
                0 => return commit.english_tail.as_deref()?.chars().last(),
                erased if erased >= commit.chars => continue,
                _ => return None,
            }
        }
        None
    }

    /// 最近一条没被退格删掉的上屏的末字；还没上屏过时用组句开始时壳读到的应用前文。
    /// 删了一半的上屏、焦点离开后（记录已清空）又不在组句时都不知道光标前是什么，返回 `None`。
    fn previous_char(&self) -> Option<char> {
        for commit in self.recent_commits.iter().rev() {
            match commit.erased {
                0 => return commit.tail,
                erased if erased >= commit.chars => continue,
                _ => return None,
            }
        }
        if self.composition.is_empty() {
            return None;
        }
        self.rescoring_before.as_deref()?.chars().last()
    }
}
