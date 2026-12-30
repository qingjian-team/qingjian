//! 删除：退格、删字、删音节、清空与按光标位置挪动组句。

use crate::session::ShellCommand;
use crate::session::input::InputSession;

impl InputSession {
    /// 退格删除：组句中删拼音或罗马音；组句删空后的长按连发停在输入法内（issue #932）；
    /// 非组句态有补全、联系人电话邮箱或清空撤销时只收起、不删字；有上屏后联想时收起并照常删字（issue #1344）。
    pub fn backspace(&mut self, repeat: bool) -> Option<ShellCommand> {
        if !repeat {
            self.backspace_started_composing = self.is_composing();
            self.preedit_at_press = if self.backspace_started_composing {
                Some(self.raw_before_cursor())
            } else {
                None
            };
        }
        if let Some(kana) = &mut self.kana {
            if !kana.is_empty() {
                kana.backspace();
                self.refresh();
                return None;
            }
            if repeat && self.backspace_started_composing {
                return None;
            }
            return Some(ShellCommand::DeleteBackward(1));
        }
        if !self.engine.composition().is_empty() {
            if self.engine.composition().cursor() == 0 {
                self.engine.move_cursor_end();
            }
            self.engine.backspace(repeat);
            self.refresh();
            return None;
        }
        if repeat && self.backspace_started_composing {
            return None;
        }
        if !self.offer_items.is_empty() {
            self.dismiss_offers();
            return None;
        }
        if !self.follow_up_words.is_empty() {
            self.dismiss_offers();
        }
        if let Some((open, close)) = self.engine.pair_backspace() {
            return Some(ShellCommand::DeletePair {
                open: open.to_string(),
                close: close.to_string(),
            });
        }
        Some(ShellCommand::DeleteBackward(1))
    }

    /// 删掉组句里光标前的一个字母（拖删「中文逐字」关着时的一步，不动 `preedit_at_press` 与连删状态）。
    pub fn delete_composing_char(&mut self) -> bool {
        let before = self.raw_before_cursor();
        if let Some(kana) = &mut self.kana {
            if kana.is_empty() {
                return false;
            }
            kana.backspace();
            self.refresh();
            return self.raw_before_cursor().len() < before.len();
        }
        if self.engine.composition().is_empty() {
            return false;
        }
        if self.engine.composition().cursor() == 0 {
            self.engine.move_cursor_end();
        }
        self.engine.backspace(false);
        self.refresh();
        self.raw_before_cursor().len() < before.len()
    }

    /// 删掉组句里光标前的一个音节（拖删「中文逐字」开着时的一步）：全拼按最优切分、
    /// 双拼两键一音节、注音与九宫格按各自切法；日语退一字符；没在组句或已删空时不动。
    pub fn delete_syllable(&mut self) -> bool {
        let before = self.raw_before_cursor();
        if let Some(kana) = &mut self.kana {
            if kana.is_empty() {
                return false;
            }
            kana.backspace();
            self.refresh();
            return self.raw_before_cursor().len() < before.len();
        }
        if self.engine.composition().is_empty() {
            return false;
        }
        if self.engine.composition().cursor() == 0 {
            self.engine.move_cursor_end();
        }
        let removed = self.engine.delete_syllable_backward();
        self.refresh();
        removed
    }

    /// 同一段拼音里前面选好、还没上屏的词。
    pub fn held_text(&self) -> String {
        self.engine.held_text()
    }

    /// 当前组句中光标前的原始输入串（用于拖删记账与右滑逐格放回）。
    pub fn raw_before_cursor(&self) -> String {
        if let Some(kana) = &self.kana {
            return kana.raw().to_owned();
        }
        let typed = self.engine.composition().typed_text();
        let cursor = self.engine.composition().cursor();
        if cursor == 0 || cursor >= typed.len() || !typed.is_char_boundary(cursor) {
            typed
        } else {
            typed[..cursor].to_owned()
        }
    }

    /// 拖删右滑放回或删整行前补回按下删掉的组句字符：重新推入核心并刷新候选。
    pub fn push_drag_chars(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(kana) = &mut self.kana {
            for ch in text.chars() {
                kana.push(ch);
            }
            self.refresh();
            return;
        }
        for ch in text.chars() {
            self.engine.push(ch);
        }
        self.refresh();
    }

    /// 清空当前组句（九宫格「重输」）。
    pub fn clear(&mut self) {
        if let Some(kana) = &mut self.kana {
            kana.clear();
        }
        self.preedit_at_press = None;
        self.engine.clear();
        self.refresh();
    }

    /// 删除键上滑清空：按下时在组句或当前在组句都只清拼音（绝不误清输入框全文）；否则请求宿主清空光标前文字。
    pub fn clear_before(&mut self) -> Option<ShellCommand> {
        self.preedit_at_press = None;
        if self.is_composing() || self.backspace_started_composing {
            self.backspace_started_composing = false;
            if self.is_composing() {
                self.clear();
            }
            return None;
        }
        Some(ShellCommand::ClearBeforeCursor)
    }

    /// 点击拼音行移动组句光标到 `char_index` 个字符后。
    pub fn move_caret(&mut self, char_index: usize) -> bool {
        if self.kana.is_some() || self.engine.composition().is_empty() {
            return false;
        }
        if let Ok(query) = self.engine.query()
            && self.engine.move_cursor_to_marked(&query, char_index)
        {
            self.refresh();
            return true;
        }
        false
    }
}
