//! 输入语言的切换与配对语言。

use qingjian_core::RomajiComposer;

use crate::session::input::InputSession;
use crate::session::{InputLanguage, ShellCommand};

impl InputSession {
    /// 当前输入语言。
    pub fn language(&self) -> InputLanguage {
        self.language
    }

    /// 点按语言键时切到的另一侧配对语言。
    pub fn partner(&self) -> InputLanguage {
        self.partner
    }

    /// 当前是否中文模式。
    pub fn chinese_mode(&self) -> bool {
        self.language == InputLanguage::Chinese
    }

    /// 当前是否日语罗马音模式。
    pub fn japanese_mode(&self) -> bool {
        self.language == InputLanguage::Japanese
    }

    /// 配置「换语言时保留中文」。
    pub fn set_keep_chinese(&mut self, keep_chinese: bool) {
        self.keep_chinese = keep_chinese;
        if keep_chinese && self.language != InputLanguage::Chinese {
            self.partner = InputLanguage::Chinese;
        }
    }

    /// 点按语言键：在当前语言与配对语言之间切换（组句中先将原始输入或假名上屏）。
    pub fn toggle_language(&mut self) -> Option<ShellCommand> {
        let next = self.partner;
        self.partner = self.language;
        self.apply_language(next)
    }

    /// 长按语言键或外部设置显式选择一种语言。
    pub fn choose_language(&mut self, target: InputLanguage) -> Option<ShellCommand> {
        if self.language == target {
            return None;
        }
        self.partner = if self.keep_chinese && target != InputLanguage::Chinese {
            InputLanguage::Chinese
        } else {
            self.language
        };
        self.apply_language(target)
    }

    /// 显式恢复保存的当前语言与配对语言。
    pub fn restore_languages(
        &mut self,
        language: InputLanguage,
        partner: InputLanguage,
    ) -> Option<ShellCommand> {
        self.partner = if partner == language {
            if language == InputLanguage::Chinese {
                InputLanguage::English
            } else {
                InputLanguage::Chinese
            }
        } else {
            partner
        };
        self.apply_language(language)
    }

    /// 显式设置中 / 英模式（兼容旧接口）。
    pub fn set_chinese_mode(&mut self, chinese: bool) -> Option<ShellCommand> {
        self.choose_language(if chinese {
            InputLanguage::Chinese
        } else {
            InputLanguage::English
        })
    }

    pub(in crate::session::input) fn apply_language(
        &mut self,
        next: InputLanguage,
    ) -> Option<ShellCommand> {
        if self.language == next {
            return None;
        }
        let settled = self.settle();
        self.language = next;
        match next {
            InputLanguage::Chinese => {
                self.engine.set_english_mode(false);
                self.kana = None;
            }
            InputLanguage::English => {
                self.engine.set_english_mode(true);
                self.kana = None;
            }
            InputLanguage::Japanese => {
                self.engine.set_english_mode(false);
                self.kana = Some(RomajiComposer::default());
            }
        }
        self.refresh();
        settled
    }
}
