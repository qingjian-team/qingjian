use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::protocol::{KeyEvent, KeyModifiers};

use super::modifiers::Modifiers;

/// 修饰键 + 一个字母键的组合，配置里写成 `control+option+t`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct KeyCombo {
    /// 修饰键，至少一个。
    pub modifiers: Modifiers,

    /// 字母、数字或句号键（小写）。
    pub key: char,
}

/// 按虚拟键判断快捷键：Server 与 TSF 都用这一份，别各写一套。
/// 不按平台裁掉：协议类型跨平台编译（见 `protocol` 模块注释），Linux / macOS 上也要编得过。
impl KeyCombo {
    /// 配置里的键字符对应的虚拟键：字母 / 数字就是大写 ASCII，`.` 是 `VK_OEM_PERIOD`。
    /// Ctrl 组合下 `character` 不一定是原字符，所以按虚拟键比。
    pub fn virtual_key(self) -> u32 {
        match self.key {
            '.' => 0xBE,
            key => key.to_ascii_uppercase() as u32,
        }
    }

    /// 按键是否命中这个组合：虚拟键 + 物理修饰键（不含 Caps / 中英模式两个状态位）。
    pub fn matches(self, event: &KeyEvent) -> bool {
        event.virtual_key == self.virtual_key()
            && event.modifiers.chord() == KeyModifiers::from(self.modifiers)
    }
}

impl KeyCombo {
    pub const TRADITIONAL_DEFAULT: Self = Self {
        modifiers: Modifiers::SHIFT_CONTROL,
        key: 'f',
    };

    /// 采用相邻键换位纠错提示的快捷键（Windows，见 `[shortcut] accept_transpose_hint`）。
    pub const TRANSPOSE_HINT_DEFAULT: Self = Self {
        modifiers: Modifiers::SHIFT_CONTROL,
        key: 'j',
    };

    /// 空闲时打开符号面板的快捷键（Windows，见 `[shortcut] symbol_panel`）。
    pub const SYMBOL_PANEL_DEFAULT: Self = Self {
        modifiers: Modifiers::SHIFT_CONTROL,
        key: 'z',
    };

    /// 空闲态不占用 Shift 大写输入或 Windows 系统组合键。
    pub fn can_open_symbol_panel(self) -> bool {
        let m = self.modifiers;
        !m.command && (m.control || m.option) && self.key.is_ascii_alphanumeric()
    }

    /// Windows 是 Ctrl + Alt + V；macOS 是 ⌘⇧V，剪贴板工具常用这个，⌃⌥ 在 mac 上不顺手。
    #[cfg(not(target_os = "macos"))]
    pub const CLIPBOARD_DEFAULT: Self = Self {
        key: 'v',
        ..Self::TRANSLATE_DEFAULT
    };

    #[cfg(target_os = "macos")]
    pub const CLIPBOARD_DEFAULT: Self = Self {
        modifiers: Modifiers {
            option: false,
            shift: true,
            control: false,
            command: true,
        },
        key: 'v',
    };

    /// 单字模式：Ctrl + D，只在组句时拿走。
    pub const SINGLE_CHARS_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'd',
    };

    /// 按词跳：Ctrl + V，只在组句时拿走（组句中粘贴会粘到拼音后面，用不上）。
    pub const NEXT_WORD_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'v',
    };

    /// macOS 设置里开启「删除音节」时填入的组合键，缺省不绑定。
    pub const DELETE_SYLLABLE_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'w',
    };

    /// macOS 设置里开启「清空组句」时填入的组合键，缺省不绑定。
    pub const CANCEL_COMPOSITION_DEFAULT: Self = Self {
        modifiers: Modifiers::CONTROL,
        key: 'u',
    };

    pub const PREDICT_DEFAULT: Self = Self {
        key: 'j',
        ..Self::TRANSLATE_DEFAULT
    };

    pub const TRANSLATE_PANEL_DEFAULT: Self = Self {
        key: 'y',
        ..Self::TRANSLATE_DEFAULT
    };

    pub const TRANSLATE_DEFAULT: Self = Self {
        modifiers: Modifiers {
            option: true,
            shift: false,
            control: true,
            command: false,
        },
        key: 't',
    };

    /// 配置文件里的写法。
    pub fn key_string(&self) -> String {
        format!("{}+{}", self.modifiers.key(), self.key)
    }

    /// 给人看的写法：`⌃⌥T`。
    pub fn label(&self) -> String {
        format!(
            "{}{}",
            self.modifiers.label(),
            self.key.to_ascii_uppercase()
        )
    }
}

impl Default for KeyCombo {
    fn default() -> Self {
        Self::TRANSLATE_DEFAULT
    }
}

impl FromStr for KeyCombo {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (modifiers, key) = text
            .trim()
            .rsplit_once('+')
            .ok_or_else(|| format!("expected modifiers+key, got {text:?}"))?;
        let mut chars = key.trim().chars();
        let (Some(key), None) = (chars.next(), chars.next()) else {
            return Err(format!("key must be a single character: {key:?}"));
        };
        if !key.is_ascii_alphanumeric() && key != '.' {
            return Err(format!("key must be a letter, digit or period: {key:?}"));
        }
        Ok(Self {
            modifiers: modifiers.parse()?,
            key: key.to_ascii_lowercase(),
        })
    }
}

impl TryFrom<String> for KeyCombo {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        text.parse()
    }
}

impl From<KeyCombo> for String {
    fn from(combo: KeyCombo) -> Self {
        combo.key_string()
    }
}

impl fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.key_string())
    }
}

#[cfg(test)]
mod tests {
    use super::KeyCombo;

    #[test]
    fn parses_and_labels() {
        let combo: KeyCombo = "control+option+t".parse().unwrap();
        assert_eq!(combo, KeyCombo::TRANSLATE_DEFAULT);
        assert_eq!(
            "ctrl+shift+j".parse::<KeyCombo>().unwrap(),
            KeyCombo::TRANSPOSE_HINT_DEFAULT
        );
        assert_eq!(combo.label(), "⌃⌥T");
        assert_eq!(combo.key_string(), "control+option+t");
        assert!("t".parse::<KeyCombo>().is_err());
        assert!("option+tt".parse::<KeyCombo>().is_err());
        assert!("option+-".parse::<KeyCombo>().is_err());
        for option in ["control+shift+t", "control+option+e", "shift+command+9"] {
            assert_eq!(option.parse::<KeyCombo>().unwrap().key_string(), option);
        }
    }
}
