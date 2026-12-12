//! `Host` 上与中英 / 越南语切换、按应用记忆及模式提示（OSD）相关的胶水方法。

use std::time::{Duration, Instant};

use qingjian_platform::TranslateHighlightTrigger;

use crate::host::Host;
use crate::imk::modifiers;

use super::is_shift_key;

impl Host {
    /// 组句中翻译高亮候选的触发修饰键单击判定。返回 true 表示一次完整单击。
    /// 只处理 Option / Control（符号触发走 text.rs），低版本/关闭时恒 false。
    pub fn trigger_modifier_event(&mut self, key_code: u16, down: bool) -> bool {
        let is_target = match self.translate_highlight {
            TranslateHighlightTrigger::Option => matches!(key_code, 49 | 61),
            TranslateHighlightTrigger::Control => matches!(key_code, 59 | 62),
            _ => return false,
        };
        if !is_target {
            self.trigger_pending = None;
            return false;
        }
        if down {
            self.trigger_pending = Some((key_code, Instant::now()));
            return false;
        }
        // 抬起：pending 必须是同一个键、时长在 300ms 内（与 Shift 单击同口径）。
        match self.trigger_pending.take() {
            Some((down_key, at)) if down_key == key_code && at.elapsed() <= Duration::from_millis(300) => true,
            _ => false,
        }
    }

    /// 键码是否为左右 Shift（56 / 60）。
    pub fn is_shift_key(key_code: u16) -> bool {
        is_shift_key(key_code)
    }

    /// 定时器处理 400 ms 内没有第二下的 Shift；没勾单击 Shift 时只清掉双击等待。
    pub fn resolve_pending_shift(&mut self) -> bool {
        let switched = self.mode_switch.resolve_pending();
        self.indicator
            .set_fast_poll(self.mode_switch.has_pending_tap());
        if !switched {
            return false;
        }
        tracing::info!(
            english = self.english_mode(),
            vietnamese = self.vietnamese_mode(),
            "shift single-tap switched input mode"
        );
        self.refresh_mode_ui();
        self.render();
        true
    }

    /// 中英模式：关掉英文模式时固定中文；勾了「单击 Shift」时由 Shift 的切换决定（Caps Lock 退化成只管大小写），没勾看 Caps Lock。
    pub fn english_mode(&self) -> bool {
        if self.mode_switch.vietnamese() || self.mode_switch.english_off() {
            return false;
        }
        if self.mode_switch.enabled() {
            self.mode_switch.english()
        } else {
            modifiers::caps_lock_on()
        }
    }

    pub fn vietnamese_mode(&self) -> bool {
        self.mode_switch.vietnamese()
    }

    /// 英文模式下一个字母要不要大写：勾了「单击 Shift」时 Caps Lock 只管大小写（与 Shift 异或）；
    /// 没勾时 Caps Lock 就是中英开关，不参与大小写。
    pub fn english_letter_uppercase(&self) -> bool {
        if self.mode_switch.enabled() {
            modifiers::shift_down() != modifiers::caps_lock_on()
        } else {
            modifiers::shift_down()
        }
    }

    /// 收到了修饰键事件（`recognizedEvents:` 里的 flagsChanged）：Shift 的按下 / 抬起在这里判定，
    /// 这次切换了中英返回 `true`。
    pub fn shift_event(&mut self, key_code: u16, down: bool) -> bool {
        let switched = self.mode_switch.shift_event(key_code, down);
        self.indicator
            .set_fast_poll(self.mode_switch.has_pending_tap());
        if !switched {
            return false;
        }
        tracing::info!(
            english = self.english_mode(),
            vietnamese = self.vietnamese_mode(),
            "shift switched input mode"
        );
        self.refresh_mode_ui();
        self.render();
        true
    }

    /// 中英模式或 Caps Lock 可能变了：刷新状态条与候选窗口的输入状态，变了就弹一次右上角提示。
    ///
    /// 中英变了显示「中」/「英」（优先）；只有大小写变了才显示「大写」/「小写」——后者出现在勾了
    /// 「单击 Shift」之后，那时 Caps Lock 退化成只管大小写。
    pub fn refresh_mode_ui(&mut self) {
        let english = self.english_mode();
        let vietnamese = self.vietnamese_mode();
        self.indicator.update(english, vietnamese);
        let caps = modifiers::caps_lock_on();
        // 第一次只记不弹：启动或刚激活时不该凭空冒一个提示
        if self
            .last_osd_vietnamese
            .is_some_and(|last| last != vietnamese)
        {
            self.osd.show(if vietnamese {
                "越"
            } else if english {
                "英"
            } else {
                "中"
            });
        } else if self.last_osd_english.is_some_and(|last| last != english) {
            self.osd.show(if english { "英" } else { "中" });
        } else if self.last_osd_caps.is_some_and(|last| last != caps) {
            self.osd.show(if caps { "大写" } else { "小写" });
        }
        self.last_osd_english = Some(english);
        self.last_osd_vietnamese = Some(vietnamese);
        self.last_osd_caps = Some(caps);
    }

    /// 停用时忘掉已提示过的状态：下次激活的第一次刷新只记不弹，焦点来回挪不至于弹提示。
    pub fn forget_osd_state(&mut self) {
        self.last_osd_english = None;
        self.last_osd_vietnamese = None;
        self.last_osd_caps = None;
    }

    /// 应用切换时按需恢复该应用上次记住的中英状态；状态变化时记一条日志。
    pub fn activate_app_mode(&mut self, bundle: Option<&str>) -> bool {
        let changed = self.mode_switch.activate_app(bundle);
        self.indicator
            .set_fast_poll(self.mode_switch.has_pending_tap());
        if changed {
            tracing::info!(
                bundle = bundle.unwrap_or("-"),
                english = self.english_mode(),
                vietnamese = self.vietnamese_mode(),
                "restored per-app input mode"
            );
        }
        changed
    }

    /// 把 OSD 的中英 / 越南语基准同步到当前模式，不弹出右上角提示。
    /// 跨应用切换若先收到新应用的 `activateServer:` 而未经过 `deactivateServer:`，
    /// 同步基准可防止下一次定时刷新误以为用户主动切换而弹 OSD。
    pub fn sync_osd_mode_baseline(&mut self) {
        self.last_osd_english = Some(self.english_mode());
        self.last_osd_vietnamese = Some(self.vietnamese_mode());
    }

    /// 静默同步菜单栏「中 / 英」状态与 OSD 基准值，不弹出右上角切换提示。
    pub fn sync_mode_indicator_silently(&mut self) {
        let english = self.english_mode();
        let vietnamese = self.vietnamese_mode();
        self.indicator.update(english, vietnamese);
        self.sync_osd_mode_baseline();
    }

    /// 任一按键按下：除 Shift 自己以外的任何键（含别的修饰键）都作废待定的单击 Shift
    /// （Shift + 字母 / Shift + Cmd 组合都不该被当成单击）。
    pub fn note_key(&mut self, key_code: u16) -> bool {
        // 触发修饰键的按下走 FlagsChanged 单独分支；任何 KeyDown 都说明这不是单按，作废待定。
        self.trigger_pending = None;
        if !is_shift_key(key_code) {
            // 用户不等双击窗口就开始打字：勾了单击 Shift 才先切模式，再处理这个键。
            let switched = if self.mode_switch.has_pending_tap() && self.mode_switch.enabled() {
                self.mode_switch.pending_tap = None;
                self.mode_switch.single_switch();
                self.refresh_mode_ui();
                true
            } else {
                self.mode_switch.pending_tap = None;
                false
            };
            self.indicator.set_fast_poll(false);
            self.mode_switch.note_key();
            return switched;
        }
        false
    }
}
