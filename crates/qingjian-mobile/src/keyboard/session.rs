//! 组句收尾与联想：补全、云联想轮询、撤销条、落定与重置会话。

use crate::keyboard::MobileKeyboard;
use crate::session::ShellCommand;

impl MobileKeyboard {
    /// 非组句态按光标前文字刷新邮箱后缀或算式结果补全；有变化返回 true。
    pub fn complete(&mut self, before_cursor: &str) -> bool {
        if self.session.complete(before_cursor) {
            self.candidates_dirty = true;
            true
        } else {
            false
        }
    }

    /// 当前是否开启自动云联想且正在组句。
    pub fn prediction_active(&self) -> bool {
        self.session.prediction_active()
    }

    /// 轮询云联想结果并插入候选条，有新候选返回 true。
    pub fn poll_prediction(&mut self) -> bool {
        if self.session.poll_prediction() {
            self.candidates_dirty = true;
            true
        } else {
            false
        }
    }

    /// 删除键上滑清空光标前文字后，在候选条展示「撤销」项。
    pub fn offer_undo_clear(&mut self, text: &str) {
        self.session.offer_undo_clear(text);
        self.candidates_dirty = true;
    }

    /// 焦点切换或键盘收起：重置组句与触摸状态，并将学习数据落盘。
    /// 收尾当前组句（上屏拼音原始串 / 日语平假名 / 注音首候选），供语音启动等场景使用。
    pub fn settle_session(&mut self) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        if let Some(cmd) = self.session.settle() {
            commands.push(cmd);
        }
        self.gesture.reset_candidate_scroll();
        self.candidates_dirty = true;
        self.ensure_candidate_slots();
        self.surface.invalidate();
        commands
    }

    pub fn reset_session(&mut self) {
        self.close_panel();
        self.choice_popup = None;
        self.fling = None;
        self.voice_hold_pointer = None;
        self.panel_repeat = None;
        self.emoji_long_press = None;
        self.clip_image_long_press = None;
        self.clip_preview_pointer = None;
        self.pieces_long_press = None;
        self.pieces_preview.clear();
        self.strip_button_pointer = None;
        self.preedit_drag = None;
        self.toolbar_drag = None;
        self.side_scroll_px = 0.0;
        self.side_drag = None;
        self.resizing = false;
        self.resize_start_percent = None;
        self.clear_delete_drag_state();
        self.gesture.cancel_all();
        self.gesture.reset_shift();
        self.gesture.reset_candidate_scroll();
        self.session.reset();
        self.candidates_dirty = true;
    }
}
