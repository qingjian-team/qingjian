//! 删除键的划键与拖删：删词、删整行、逐格放回与「撤销」。

pub(in crate::keyboard) mod line_plan;
pub(in crate::keyboard) mod step;

use crate::keyboard::MobileKeyboard;
use crate::keyboard::delete::line_plan::LineDeletePlan;
use crate::keyboard::delete::step::DeletedStep;

/// 按 UTF-16 单位长度从字符串末尾切出完整后缀（保证落在字符边界上）。
pub fn slice_tail_utf16(text: &str, utf16_len: usize) -> &str {
    if utf16_len == 0 || text.is_empty() {
        return "";
    }
    let mut acc = 0usize;
    let mut start = text.len();
    for (idx, ch) in text.char_indices().rev() {
        let len = ch.len_utf16();
        if acc + len > utf16_len {
            break;
        }
        acc += len;
        start = idx;
        if acc == utf16_len {
            break;
        }
    }
    &text[start..]
}

/// 拖删一格记账：按下删除键先删掉的末尾字符 `head` 接在后面删掉的 `removed` 之后，放回顺序与原文一致。
pub fn deleted_step(removed: &str, head: Option<char>) -> String {
    match head {
        Some(ch) => {
            let mut out = String::with_capacity(removed.len() + ch.len_utf8());
            out.push_str(removed);
            out.push(ch);
            out
        }
        None => removed.to_owned(),
    }
}

/// 按下删除键那一下从组句里删掉的后缀（按下前 `at_press` 去掉现在剩下的 `now`）。
pub fn press_deleted_tail(at_press: Option<&str>, now: &str) -> Option<String> {
    let at_press = at_press?;
    if at_press.len() > now.len() && at_press.starts_with(now) {
        Some(at_press[now.len()..].to_owned())
    } else {
        None
    }
}

/// 逐字还是按段，只由被删字符是否汉字决定（与 `qingjian_core::text::is_han` 同一套边界）。
pub fn delete_step_by_char(target: char, by_char_chinese: bool, by_char_english: bool) -> bool {
    if qingjian_core::text::is_han(target) {
        by_char_chinese
    } else {
        by_char_english
    }
}

/// 算删整行这一下：把按下删除键已经删掉的行尾一字算回整行与「撤销」。
pub fn line_delete_plan(before: Option<&str>, remaining: &str) -> Option<LineDeletePlan> {
    let base = before
        .filter(|b| b.starts_with(remaining))
        .unwrap_or(remaining);
    let length_utf16 = qingjian_core::text::line_tail_length(base);
    if length_utf16 == 0 {
        return None;
    }
    let removed = slice_tail_utf16(base, length_utf16).to_owned();
    let base_utf16: usize = base.encode_utf16().count();
    let remaining_utf16: usize = remaining.encode_utf16().count();
    let already_deleted = base_utf16.saturating_sub(remaining_utf16);
    let delete_utf16 = length_utf16
        .saturating_sub(already_deleted)
        .min(remaining_utf16);
    let to_delete = slice_tail_utf16(remaining, delete_utf16).to_owned();
    let remaining_after = remaining[..remaining.len() - to_delete.len()].to_owned();
    Some(LineDeletePlan {
        to_delete,
        removed,
        remaining_after,
    })
}

impl MobileKeyboard {
    /// 宿主在 `PrepareBackspace` 时回传删除键按下前光标前的正文快照。
    pub fn set_before_backspace(&mut self, text: &str) {
        self.before_backspace = Some(text.to_owned());
    }

    /// 清除退格前快照（提交文字、挪光标或切输入框时）。
    pub fn clear_before_backspace(&mut self) {
        self.before_backspace = None;
    }

    /// 删除键下滑删整行：按光标前当前正文与按下快照计算还要删掉的后缀，并把整行记入「撤销」。
    pub fn apply_delete_line(&mut self, remaining: &str) -> String {
        let before = self.before_backspace.take();
        let Some(plan) = line_delete_plan(before.as_deref(), remaining) else {
            return String::new();
        };
        if !plan.removed.is_empty() {
            self.session
                .offer_undo_clear_anchored(&plan.removed, &plan.remaining_after);
            self.candidates_dirty = true;
        }
        plan.to_delete
    }

    /// 删除键快速左划删一词（非组句态）：计算还要删掉的后缀，并把该词记入「撤销」。
    pub fn apply_delete_word(&mut self, remaining: &str) -> String {
        self.delete_word_step(remaining, true).unwrap_or_default()
    }

    /// 删除键左拖在非组句态删一格：`None` 表示已经删不动应停循环，`Some(to_delete)` 表示本格已记账
    /// （空串代表按下那一下已删掉这一段如单汉字/标点，无需再删但仍可继续下一格）。
    pub fn apply_delete_drag_step(&mut self, remaining: &str) -> Option<String> {
        if self.drag_before.is_none() {
            self.drag_before = self
                .before_backspace
                .clone()
                .or_else(|| Some(remaining.to_owned()));
        }
        if remaining.is_empty() {
            if let Some(first) = self
                .before_backspace
                .take()
                .and_then(|s| s.chars().next_back())
            {
                self.drag_deleted.push(DeletedStep {
                    text: first.to_string(),
                    composing: false,
                });
                return Some(String::new());
            }
            return None;
        }
        let target = remaining.chars().next_back()?;
        let cfg = self.gesture.config();
        // 已上屏汉字始终一格一字（与 word_tail_length 一致）；仅英文/数字在开启英文逐字时按单字符步进
        if !qingjian_core::text::is_han(target)
            && delete_step_by_char(
                target,
                cfg.flick_delete_by_char_chinese,
                cfg.flick_delete_by_char_english,
            )
        {
            let head = self
                .before_backspace
                .take()
                .and_then(|s| s.chars().next_back());
            if let Some(ch) = head
                && !qingjian_core::text::is_word_char(ch)
                && !ch.is_whitespace()
            {
                self.drag_deleted.push(DeletedStep {
                    text: ch.to_string(),
                    composing: false,
                });
                return Some(String::new());
            }
            let ch_str = target.to_string();
            let step = deleted_step(&ch_str, head);
            self.drag_deleted.push(DeletedStep {
                text: step,
                composing: false,
            });
            return Some(ch_str);
        }
        self.delete_word_step(remaining, false)
    }

    /// 删除键左拖在非组句态松手结算：把本笔净删掉的正文记成一条「撤销」，若全部放回则清掉撤销条。
    pub fn finish_delete_drag(&mut self, now_before_cursor: &str) -> bool {
        self.before_backspace = None;
        self.drag_deleted.clear();
        let Some(before) = self.drag_before.take() else {
            return false;
        };
        if before == now_before_cursor || !before.starts_with(now_before_cursor) {
            if self.session.dismiss_undo() {
                self.candidates_dirty = true;
                return true;
            }
            return false;
        }
        let removed = &before[now_before_cursor.len()..];
        if removed.is_empty() {
            if self.session.dismiss_undo() {
                self.candidates_dirty = true;
                return true;
            }
            return false;
        }
        self.session
            .offer_undo_clear_anchored(removed, now_before_cursor);
        self.candidates_dirty = true;
        true
    }

    pub(in crate::keyboard) fn delete_word_step(
        &mut self,
        remaining: &str,
        offer_undo: bool,
    ) -> Option<String> {
        let first = self
            .before_backspace
            .take()
            .and_then(|s| s.chars().next_back());
        let swallowed =
            first.is_some_and(|c| !qingjian_core::text::is_word_char(c) && !c.is_whitespace());
        if swallowed {
            if let Some(ch) = first {
                let s = ch.to_string();
                self.drag_deleted.push(DeletedStep {
                    text: s.clone(),
                    composing: false,
                });
                if offer_undo {
                    self.session.offer_undo_clear_anchored(&s, remaining);
                    self.candidates_dirty = true;
                }
                return Some(String::new());
            }
            return None;
        }
        if remaining.is_empty() {
            if let Some(ch) = first {
                let s = ch.to_string();
                self.drag_deleted.push(DeletedStep {
                    text: s.clone(),
                    composing: false,
                });
                if offer_undo {
                    self.session.offer_undo_clear_anchored(&s, remaining);
                    self.candidates_dirty = true;
                }
                return Some(String::new());
            }
            return None;
        }
        let length_utf16 = qingjian_core::text::word_tail_length(remaining);
        if length_utf16 == 0 {
            return None;
        }
        let removed = slice_tail_utf16(remaining, length_utf16).to_owned();
        let step = deleted_step(&removed, first);
        self.drag_deleted.push(DeletedStep {
            text: step.clone(),
            composing: false,
        });
        if offer_undo && !step.is_empty() {
            let remaining_after = &remaining[..remaining.len() - removed.len()];
            self.session
                .offer_undo_clear_anchored(&step, remaining_after);
            self.candidates_dirty = true;
        }
        Some(removed)
    }

    pub(in crate::keyboard) fn delete_composing_step(&mut self) -> bool {
        if !self.session.is_composing() {
            if let Some(tail) = self.drag_press_tail.take()
                && !tail.is_empty()
            {
                self.drag_deleted.push(DeletedStep {
                    text: tail,
                    composing: true,
                });
                return true;
            }
            return false;
        }
        let before = self.session.raw_before_cursor();
        let held = self.session.held_text();
        let by_syllable = self.gesture.config().flick_delete_by_char_chinese;
        let ok = if by_syllable {
            self.session.delete_syllable()
        } else {
            self.session.delete_composing_char()
        };
        if !ok {
            return false;
        }
        let after = self.session.raw_before_cursor();
        // 删音节把拼音删空时 Core 撤回了前面选的词，`after` 是接回来的那段：这一格删掉的是整个 `before`
        let removed = if by_syllable && self.session.held_text() != held {
            before.as_str()
        } else if after.len() < before.len() && before.starts_with(&after) {
            &before[after.len()..]
        } else {
            return false;
        };
        let tail = self.drag_press_tail.take();
        let mut step = removed.to_owned();
        if let Some(t) = tail {
            step.push_str(&t);
        }
        self.drag_deleted.push(DeletedStep {
            text: step,
            composing: true,
        });
        true
    }

    pub(in crate::keyboard) fn clear_delete_drag_state(&mut self) {
        self.before_backspace = None;
        self.drag_deleted.clear();
        self.drag_preedit_before = None;
        self.drag_press_tail = None;
        self.drag_before = None;
    }
}
