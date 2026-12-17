//! 组句中「翻译高亮候选」的触发方式（三选一）。
//!
//! 配置里存字符串（`"option"` / `"control"` / 单个符号 / 空串关闭），解析成这里的枚举；
//! 读错的写法退回缺省 Option，不让整份配置解析失败。

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 触发一次高亮候选翻译的信号。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TranslateHighlightTrigger {
    /// 单按 Option。
    Option,
    /// 单按 Control（缺省：Option 单按在 macOS 上常不发 FlagsChanged，Control 稳定可用）。
    #[default]
    Control,
    /// 组句中按这个 ASCII 符号。
    Symbol(char),
    /// 关闭。
    Off,
}

impl TranslateHighlightTrigger {
    /// 解析配置字符串；无法识别时退回缺省（Option）。
    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "" => Self::Off,
            "option" | "opt" | "alt" => Self::Option,
            "control" | "ctrl" => Self::Control,
            other => {
                let mut chars = other.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if c.is_ascii_graphic() && !c.is_ascii_alphanumeric() => {
                        Self::Symbol(c)
                    }
                    _ => Self::default(),
                }
            }
        }
    }
}

/// 配置里的字符串写法 ↔ 枚举，供 `ShortcutConfig` 的那个 Copy 字段用。
pub(super) mod serde_trigger {
    use super::*;

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<TranslateHighlightTrigger, D::Error> {
        let text = String::deserialize(d)?;
        Ok(TranslateHighlightTrigger::parse(&text))
    }

    pub fn serialize<S: Serializer>(
        value: &TranslateHighlightTrigger,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        let text = match value {
            TranslateHighlightTrigger::Option => "option".to_owned(),
            TranslateHighlightTrigger::Control => "control".to_owned(),
            TranslateHighlightTrigger::Symbol(c) => c.to_string(),
            TranslateHighlightTrigger::Off => String::new(),
        };
        s.serialize_str(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_three_choices_and_off() {
        assert_eq!(
            TranslateHighlightTrigger::parse("option"),
            TranslateHighlightTrigger::Option
        );
        assert_eq!(
            TranslateHighlightTrigger::parse("control"),
            TranslateHighlightTrigger::Control
        );
        assert_eq!(
            TranslateHighlightTrigger::parse("`"),
            TranslateHighlightTrigger::Symbol('`')
        );
        assert_eq!(
            TranslateHighlightTrigger::parse(""),
            TranslateHighlightTrigger::Off
        );
        assert_eq!(
            TranslateHighlightTrigger::parse("nonsense"),
            TranslateHighlightTrigger::default()
        );
        assert_eq!(
            TranslateHighlightTrigger::default(),
            TranslateHighlightTrigger::Control
        );
    }
}
