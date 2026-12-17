//! 输入语言：当前语言、配对语言、长按语言键选语言与把选择同步回宿主。

use crate::keyboard::MobileKeyboard;
use crate::session::{InputLanguage, ShellCommand};

impl MobileKeyboard {
    /// 配置「换语言时保留中文」。
    pub fn set_keep_chinese(&mut self, keep_chinese: bool) {
        self.session.set_keep_chinese(keep_chinese);
        self.sync_language_spec();
    }

    /// 显式切换当前输入语言（中文 / 英文 / 日语）。
    pub fn choose_language(&mut self, language: InputLanguage) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        if let Some(cmd) = self.session.choose_language(language) {
            commands.push(cmd);
        }
        self.metrics.chinese_mode = self.session.chinese_mode();
        self.sync_language_spec();
        self.gesture.reset_shift();
        self.gesture.reset_candidate_scroll();
        self.rebuild_layout();
        commands
    }

    /// 恢复持久化的当前语言与配对语言（与现态一致时直接跳过，避免冗余布局重建）。
    pub fn restore_languages(
        &mut self,
        language: InputLanguage,
        partner: InputLanguage,
    ) -> Vec<ShellCommand> {
        let mut commands = Vec::new();
        let effective_partner = if partner == language {
            if language == InputLanguage::Chinese {
                InputLanguage::English
            } else {
                InputLanguage::Chinese
            }
        } else {
            partner
        };
        if self.session.language() == language && self.session.partner() == effective_partner {
            return commands;
        }
        if let Some(cmd) = self.session.restore_languages(language, partner) {
            commands.push(cmd);
        }
        self.metrics.chinese_mode = self.session.chinese_mode();
        self.sync_language_spec();
        self.gesture.reset_shift();
        self.gesture.reset_candidate_scroll();
        self.rebuild_layout();
        commands
    }

    /// 把当前输入语言与配对语言写入 `SetSetting` 队列，供宿主持久化。
    pub(in crate::keyboard) fn push_language_settings(&self, commands: &mut Vec<ShellCommand>) {
        commands.push(ShellCommand::SetSetting {
            key: "language".to_owned(),
            value: self.session.language().setting_value().to_owned(),
        });
        commands.push(ShellCommand::SetSetting {
            key: "language_partner".to_owned(),
            value: self.session.partner().setting_value().to_owned(),
        });
    }

    /// 当前输入语言。
    pub fn language(&self) -> InputLanguage {
        self.session.language()
    }

    /// 点按语言键切到的另一侧配对语言。
    pub fn partner(&self) -> InputLanguage {
        self.session.partner()
    }

    pub(in crate::keyboard) fn sync_language_spec(&mut self) {
        self.layout_spec.language = self.session.language();
        self.layout_spec.partner = self.session.partner();
    }
}
