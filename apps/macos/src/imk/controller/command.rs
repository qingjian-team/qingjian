//! 命令键（回车、退格、方向键、Tab、Esc 等）的处理。

use super::*;
use qingjian_core::Backspace;
use qingjian_core::candidate::arrows::Arrow;

impl QingjianInputController {
    /// 组句期间所有编辑动作都由我们接管；不认识的一律吞掉，否则应用会动光标、丢 marked text。
    /// `repeat` 是这一记是不是按住不放的自动重复（`NSEvent.isARepeat()`）。
    /// 退格用它区分「手一直按着」和「手一下一下点」，见 issue #932。
    pub(super) fn handle_command(
        &self,
        selector: Sel,
        repeat: bool,
        client: TextClient<'_>,
    ) -> bool {
        tracing::debug!(selector = %selector, "didCommandBySelector");
        self.note_application(&client);
        let composing = host::with(|h| !h.engine.composition().is_empty()).unwrap_or(false);
        if !composing {
            // 删的是应用里的文字：刚上屏的词被整个删掉是「选错了」的信号，Engine 记着；
            // 按词 / 按行删的数不清删了几个字，撤销的账就不记了。
            //
            // 退格要先问 Core：组句刚被删空之后，那一记自动重复该吞在输入法里（issue #932），
            // 别让它接着删掉应用里已经上屏的字。只有 Core 说 `Released` 才真的放给应用。
            if selector == sel!(deleteBackward:) {
                let verdict =
                    host::with(|h| h.engine.backspace(repeat)).unwrap_or(Backspace::Released);
                return match verdict {
                    Backspace::Released => {
                        self.pair_backspace_forward_delete(repeat, client);
                        host::with(|h| h.engine.note_backspace());
                        false
                    }
                    Backspace::Deleted | Backspace::Held => true,
                };
            } else if selector == sel!(deleteWordBackward:)
                || selector == sel!(deleteToBeginningOfLine:)
            {
                // 按词 / 按行删除无法确定删了几个字：清空当前框的本地历史避免把已删文本喂给模型
                host::with(|h| {
                    h.engine.break_chain();
                    h.engine.enter_input_box();
                });
            } else if selector == sel!(deleteForward:)
                || selector == sel!(moveLeft:)
                || selector == sel!(moveRight:)
                || selector == sel!(moveUp:)
                || selector == sel!(moveDown:)
                || selector == sel!(moveWordLeft:)
                || selector == sel!(moveWordRight:)
                || selector == sel!(moveToBeginningOfLine:)
                || selector == sel!(moveToEndOfLine:)
                || selector == sel!(moveToLeftEndOfLine:)
                || selector == sel!(moveToRightEndOfLine:)
                || selector == sel!(pageUp:)
                || selector == sel!(pageDown:)
                || selector == sel!(insertTab:)
            {
                host::with(|h| h.engine.break_chain());
            } else if selector == sel!(insertNewline:) {
                // 回车交给应用：文本流里是一个段落边界
                host::with(|h| h.engine.note_passthrough('\n'));
            }
            return false;
        }
        if selector == sel!(deleteBackward:) {
            host::with(|h| h.engine.backspace(repeat));
            self.refresh(client);
        } else if selector == sel!(deleteWordBackward:) {
            // ⌥⌫：删光标前一个音节
            host::with(|h| h.engine.delete_syllable_backward());
            self.refresh(client);
        } else if selector == sel!(deleteToBeginningOfLine:) {
            // ⌘⌫：删光标前的全部拼音
            host::with(|h| h.engine.delete_to_start());
            self.refresh(client);
        } else if selector != sel!(cancelOperation:)
            && selector != sel!(complete:)
            && self.restore_bare_question(client)
        {
            // 只有一个 ? 时按了回车：回车就是「把这个 ? 上屏」，吞掉，否则聊天框里会连消息一起发出去；
            // 方向键等其他键还原后交给应用
            return selector == sel!(insertNewline:);
        } else if selector == sel!(insertNewline:) {
            if host::with(|h| h.engine.is_zhuyin_mode()).unwrap_or(false) {
                self.commit_highlighted(client);
            } else {
                self.commit_raw(client);
            }
        } else if selector == sel!(cancelOperation:) || selector == sel!(complete:) {
            // TextEdit 等应用把 Esc 绑成 complete:（自动补全），也当作取消。矩阵展开着时第一下 Esc 只收回单行
            if host::with(|h| h.session.collapse()).unwrap_or(false) {
                self.render(client);
                return true;
            }
            // 辅码态里 Esc 只清码段，拼音留着
            host::with(|h| {
                if h.engine.in_aux() {
                    h.engine.clear_aux();
                } else {
                    h.engine.clear();
                    h.cancel_prediction();
                }
            });
            self.refresh(client);
        } else if selector == sel!(insertTab:) {
            // 英文模式 Tab 选中高亮的词；中文模式有整句补全时接受它，否则翻页
            if host::with(|h| h.engine.english_mode()).unwrap_or(false) {
                self.commit_highlighted(client);
            } else if !self.accept_sentence(client) {
                self.turn_page(1, client);
            }
        } else if selector == sel!(deleteForward:) {
            host::with(|h| h.engine.delete_forward());
            self.refresh(client);
        } else if selector == sel!(moveDown:) {
            if !self.two_area_arrow(Arrow::Down, client) {
                let reversed = host::with(|h| h.candidates_reversed()).unwrap_or(false);
                self.move_highlight(vertical_arrow_step(true, reversed), client);
            }
        } else if selector == sel!(moveUp:) {
            if !self.two_area_arrow(Arrow::Up, client) {
                let reversed = host::with(|h| h.candidates_reversed()).unwrap_or(false);
                self.move_highlight(vertical_arrow_step(false, reversed), client);
            }
        } else if selector == sel!(moveLeft:) {
            // 横排、高亮移动键选 ← / →：分两区走；横排矩阵开着：左右键在候选之间移动高亮；否则照旧移动拼音光标
            if !self.two_area_arrow(Arrow::Left, client) && !self.move_cells(-1, client) {
                host::with(|h| h.engine.move_cursor_left());
                self.refresh(client);
            }
        } else if selector == sel!(moveRight:) {
            if !self.two_area_arrow(Arrow::Right, client) && !self.move_cells(1, client) {
                host::with(|h| h.engine.move_cursor_right());
                self.refresh(client);
            }
        } else if selector == sel!(moveWordLeft:) {
            // ⌥←：光标往左跳一个音节
            host::with(|h| h.engine.move_cursor_syllable_left());
            self.refresh(client);
        } else if selector == sel!(moveWordRight:) {
            // ⌥→：光标往右跳一个音节
            host::with(|h| h.engine.move_cursor_syllable_right());
            self.refresh(client);
        } else if selector == sel!(moveToBeginningOfLine:) || selector == sel!(moveToLeftEndOfLine:)
        {
            host::with(|h| h.engine.move_cursor_home());
            self.refresh(client);
        } else if selector == sel!(moveToEndOfLine:) || selector == sel!(moveToRightEndOfLine:) {
            host::with(|h| h.engine.move_cursor_end());
            self.refresh(client);
        } else if selector == sel!(pageDown:) || selector == sel!(scrollPageDown:) {
            self.turn_page(1, client);
        } else if selector == sel!(pageUp:)
            || selector == sel!(scrollPageUp:)
            || selector == sel!(insertBacktab:)
        {
            self.turn_page(-1, client);
        }
        true
    }
}
