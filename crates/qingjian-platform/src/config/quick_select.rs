//! 组句中快速选第 2 / 第 3 个候选的符号键（`[shortcut] select_second` / `select_third`，缺省均关闭）。
//!
//! 常见绑定为 `;` 选第 2、`'` 选第 3（也支持 `,` 等单 ASCII 符号）。

/// 当前页第 2 / 第 3 个候选的符号直选键。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct QuickSelectKeys {
    /// 选当前页第 2 个候选的符号键（`[shortcut] select_second`）。
    pub second: Option<char>,

    /// 选当前页第 3 个候选的符号键（`[shortcut] select_third`）。
    pub third: Option<char>,
}

impl QuickSelectKeys {
    /// 开启「选第 2 候选」开关时填入的常用默认键。
    pub const SECOND_DEFAULT: char = ';';

    /// 开启「选第 3 候选」开关时填入的常用默认键。
    pub const THIRD_DEFAULT: char = '\'';

    /// 能否用作二三候选直选键：单个可见 ASCII 符号（不含字母与数字）。
    pub fn is_valid_key(symbol: char) -> bool {
        symbol.is_ascii_graphic() && !symbol.is_ascii_alphanumeric()
    }

    /// 按下的字符命中哪个 1-based 候选位次（2 或 3）；未命中返回 `None`。
    pub fn slot(self, c: char) -> Option<usize> {
        if self.second == Some(c) {
            Some(2)
        } else if self.third == Some(c) {
            Some(3)
        } else {
            None
        }
    }

    /// 按下的字符命中当前页的 0-based 偏移（1 或 2，供 `Session::index_on_page` 使用）。
    pub fn offset(self, c: char) -> Option<usize> {
        self.slot(c).map(|slot| slot - 1)
    }
}

/// 可关闭的单符号键序列化：空串表示 `None`，单个有效 ASCII 符号表示 `Some(c)`。
pub(super) mod serde_key {
    use serde::{Deserialize, Deserializer, Serializer};

    use super::QuickSelectKeys;

    pub(in crate::config) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<char>, D::Error> {
        let text = String::deserialize(deserializer)?;
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        let mut chars = trimmed.chars();
        match (chars.next(), chars.next()) {
            (Some(symbol), None) if QuickSelectKeys::is_valid_key(symbol) => Ok(Some(symbol)),
            _ => Err(serde::de::Error::custom(format!(
                "expected empty string or one ASCII symbol key, got {text:?}"
            ))),
        }
    }

    pub(in crate::config) fn serialize<S: Serializer>(
        key: &Option<char>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        match key {
            Some(symbol) => serializer.serialize_str(&symbol.to_string()),
            None => serializer.serialize_str(""),
        }
    }
}
