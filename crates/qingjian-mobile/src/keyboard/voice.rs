//! 语音输入面板：打开收起、音量、识别状态与语音上屏。

use crate::keyboard::MobileKeyboard;
use crate::panel::ActivePanel;

impl MobileKeyboard {
    /// 语音识别结果经引擎上屏（转繁体并记入输入历史与统计），返回最终应上屏的文本。
    pub fn commit_voice(&mut self, text: &str) -> String {
        let committed = self.session.commit_voice(text);
        self.candidates_dirty = true;
        committed
    }

    /// 长按空格启动语音失败时由宿主回调：若开启空格移光标则无缝切入光标移动模式。
    pub fn voice_hold_fallback(&mut self) -> bool {
        let Some(pointer_id) = self.voice_hold_pointer.take() else {
            return false;
        };
        if self.gesture.config().space_cursor && self.gesture.enter_cursor_mode(pointer_id) {
            self.surface.invalidate();
            return true;
        }
        false
    }

    /// 打开全自绘语音输入面板（由宿主在权限与识别器就绪后调用）。
    pub fn open_voice_panel(&mut self, holding: bool, action_label: &str) {
        self.voice_hold_pointer = None;
        let label = if action_label.trim().is_empty() {
            "完成"
        } else {
            action_label
        };
        self.set_panel(ActivePanel::voice(holding, label));
    }

    /// 关闭语音面板回到软键盘。
    pub fn close_voice_panel(&mut self) {
        if matches!(self.panel, ActivePanel::Voice { .. }) {
            self.close_panel();
        }
    }

    /// 推入一帧录音音量（0.0..=1.0），波形左移一格；若语音面板正开着返回 `true`。
    pub fn push_voice_level(&mut self, level: f32) -> bool {
        if let ActivePanel::Voice {
            levels, preparing, ..
        } = &mut self.panel
        {
            *preparing = false;
            levels.copy_within(1.., 0);
            if let Some(last) = levels.last_mut() {
                *last = level.clamp(0.0, 1.0);
            }
            true
        } else {
            false
        }
    }

    /// 语音面板先显示「准备中…」，等第一帧音量（[`Self::push_voice_level`]）到了再提示可以说话。
    pub fn set_voice_preparing(&mut self) -> bool {
        if let ActivePanel::Voice { preparing, .. } = &mut self.panel {
            !std::mem::replace(preparing, true)
        } else {
            false
        }
    }

    /// 切换语音面板「正在识别…」态；若状态变化返回 `true`。
    pub fn set_voice_recognizing(&mut self, recognizing: bool) -> bool {
        if let ActivePanel::Voice {
            recognizing: cur,
            holding,
            ..
        } = &mut self.panel
        {
            let changed = *cur != recognizing || (recognizing && *holding);
            *cur = recognizing;
            if recognizing {
                *holding = false;
            }
            changed
        } else {
            false
        }
    }
}
