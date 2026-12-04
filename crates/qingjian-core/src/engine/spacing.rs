//! 自动空格（`[general] auto_space`）的上下文：光标前一个字符是什么，接下来交给应用的文本前面要不要补空格。
//! 上屏译词另有一条不看开关的词间空格（[`Engine::word_space_before`]）。

use super::Engine;
use crate::spacing::{needs_space, needs_word_space};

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

    /// 中英混输里第二个英文词上屏前调：上一次是「选了词」（消耗过拼音）且两边都是西文词时补一个词间空格。
    /// 原样上屏之后不补：那串字母可能是用户自己拼的 token（`hao6`、代码片段），不该被塞空格。
    pub(super) fn english_word_space_before(&mut self, next: &str) -> bool {
        let Some(first) = next.chars().next() else {
            return false;
        };
        if !self
            .previous_word_char()
            .is_some_and(|prev| needs_word_space(prev, first))
        {
            return false;
        }
        self.note_passthrough(' ');
        true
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

    /// 最近一条没被退格删掉、且是「选了词」的上屏的末字；原样上屏、直通字符之后返回 `None`。
    fn previous_word_char(&self) -> Option<char> {
        for commit in self.recent_commits.iter().rev() {
            match commit.erased {
                0 if !commit.raw => return commit.tail,
                0 => return None,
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
