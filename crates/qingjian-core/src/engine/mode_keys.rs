//! 前缀模式键：表达式 / 问字模式的入口字母，以及 `?` 是否也当问字入口。

use serde::{Deserialize, Serialize};

use crate::shortcut::EXPRESSION_PREFIX;

/// 问字模式的标点入口：[`ModeKeys::question_mark`] 打开时任何配置下 `?` 开头都进问字模式，也是英文模式下唯一的入口。
pub const QUESTION_PREFIX: char = '?';

/// 前缀模式键，配置文件 `[shortcut]` 分节。
///
/// 搜狗 / 微软那一家的做法：用不能开头拼任何音节的字母（`v` `u` `i`）一键进模式，
/// 不要修饰键，中文模式下零冲突。缺省 `v` 表达式、`u` 问字（含 Unicode 码点）；
/// 任一项设为 [`ModeKeys::DISABLED`]（配置文件写成空串 `""`）即关闭对应字母入口（#1353）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModeKeys {
    /// 表达式模式前缀：`v1+2`、`v123`；设为 [`ModeKeys::DISABLED`]（`""`）关闭。
    #[serde(with = "serde_mode_key")]
    pub expression: char,

    /// 问字模式前缀：`usangemu`（三个木）、`u4e00`（码点）；设为 [`ModeKeys::DISABLED`]（`""`）关闭。
    #[serde(with = "serde_mode_key")]
    pub question: char,

    /// `?` 开头是否也进问字模式。缺省关：没在组句时敲的问号就是问号；
    /// 开着时缓冲区为空敲 `?` 先进问字，后面跟字母才是问题，跟别的键还原成问号。
    pub question_mark: bool,
}

mod serde_mode_key {
    use serde::{Deserialize, Deserializer, Serializer};

    use super::ModeKeys;

    pub fn serialize<S: Serializer>(key: &char, serializer: S) -> Result<S::Ok, S::Error> {
        if *key == ModeKeys::DISABLED {
            serializer.serialize_str("")
        } else {
            serializer.serialize_char(*key)
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<char, D::Error> {
        let raw = String::deserialize(deserializer)?;
        let trimmed = raw.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("off")
            || trimmed.eq_ignore_ascii_case("none")
        {
            return Ok(ModeKeys::DISABLED);
        }
        let mut chars = trimmed.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Ok(c.to_ascii_lowercase()),
            // 多字符交由 `ModeKeys::sanitized` 兜底回缺省，避免手改配置把整份文件解析挂掉
            _ => Ok('?'),
        }
    }
}

impl Default for ModeKeys {
    fn default() -> Self {
        Self {
            expression: EXPRESSION_PREFIX,
            question: 'u',
            question_mark: false,
        }
    }
}

impl ModeKeys {
    /// 能当模式键的字母：不是任何拼音音节的开头。
    pub const CANDIDATES: [char; 3] = ['v', 'u', 'i'];

    /// 关闭某个字母模式入口的哨兵值（配置文件中写作空串 `""`）。
    pub const DISABLED: char = '\0';

    /// 写入配置文件的字符串：关闭为空串 `""`，其余为单字母。
    pub fn key_string(key: char) -> String {
        if key == Self::DISABLED {
            String::new()
        } else {
            key.to_string()
        }
    }

    /// 双拼下 v / u / i 都是音节键，模式键换成对应的大写字母（Shift+V / Shift+U，搜狗 / 微软的做法）。
    pub fn shifted(self) -> Self {
        Self {
            expression: self.expression.to_ascii_uppercase(),
            question: self.question.to_ascii_uppercase(),
            question_mark: self.question_mark,
        }
    }

    /// 去掉字母模式键：形码下每个字母都是字根键，大写也让位，只剩 `?`（开着的话）进问字。
    pub fn letterless(self) -> Self {
        Self {
            expression: Self::DISABLED,
            question: Self::DISABLED,
            question_mark: self.question_mark,
        }
    }

    /// 两个键都合法（可为关闭）且启用的两键互不相同。不合法的配置整个退回缺省，不做一半。
    pub fn is_valid(&self) -> bool {
        let valid_key = |c: char| c == Self::DISABLED || Self::CANDIDATES.contains(&c);
        valid_key(self.expression)
            && valid_key(self.question)
            && (self.expression == Self::DISABLED || self.expression != self.question)
    }

    /// 非法配置退回缺省（`?` 开关照旧保留）。
    pub fn sanitized(self) -> Self {
        if self.is_valid() {
            self
        } else {
            Self {
                question_mark: self.question_mark,
                ..Self::default()
            }
        }
    }

    pub fn is_expression(&self, input: &str, zhuyin: bool) -> bool {
        self.expression != Self::DISABLED
            && input.starts_with(self.expression)
            && (!zhuyin || crate::zhuyin::layout::map_key(self.expression).is_none())
    }

    pub fn is_question(&self, input: &str, zhuyin: bool) -> bool {
        (self.question != Self::DISABLED
            && input.starts_with(self.question)
            && (!zhuyin || crate::zhuyin::layout::map_key(self.question).is_none()))
            || self.is_question_mark(input)
    }

    /// 是否以 `?` 进的问字模式：开关关着时 `?` 不是入口。
    fn is_question_mark(&self, input: &str) -> bool {
        self.question_mark && input.starts_with(QUESTION_PREFIX)
    }

    /// 问字模式下前缀之后的部分。不在问字模式时原样返回。
    pub fn question_body<'a>(&self, input: &'a str, zhuyin: bool) -> &'a str {
        if self.is_question_mark(input) {
            &input[QUESTION_PREFIX.len_utf8()..]
        } else if self.is_question(input, zhuyin) {
            &input[self.question.len_utf8()..]
        } else {
            input
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_v_and_u_and_question_mark_is_off() {
        let keys = ModeKeys::default();
        assert!(keys.is_expression("v12", false));
        assert!(keys.is_question("usangemu", false));
        assert!(!keys.is_question("?sangemu", false));
        assert_eq!(keys.question_body("usangemu", false), "sangemu");
        assert_eq!(keys.question_body("?sangemu", false), "?sangemu");
        assert!(!keys.is_question("nihao", false));
    }

    #[test]
    fn question_mark_is_an_alias_only_when_switched_on() {
        let keys = ModeKeys {
            question_mark: true,
            ..ModeKeys::default()
        };
        assert!(keys.is_question("?sangemu", false));
        assert_eq!(keys.question_body("?sangemu", false), "sangemu");
        // 双拼下字母键换成大写，`?` 开关跟着走
        let shifted = keys.shifted();
        assert!(!shifted.is_question("usangemu", false));
        assert!(shifted.is_question("Usangemu", false));
        assert!(shifted.is_expression("V1+2", false));
        assert_eq!(shifted.question_body("Usangemu", false), "sangemu");
        assert!(shifted.is_question("?sangemu", false));
        assert!(!ModeKeys::default().shifted().is_question("?x", false));
    }

    #[test]
    fn letterless_leaves_only_the_question_mark() {
        let keys = ModeKeys {
            question_mark: true,
            ..ModeKeys::default()
        };
        let letterless = keys.letterless();
        assert!(!letterless.is_expression("v1+2", false));
        assert!(!letterless.is_question("usangemu", false));
        assert!(letterless.is_question("?sangemu", false));
        assert_eq!(letterless.question_body("?sangemu", false), "sangemu");
        assert!(!ModeKeys::default().letterless().is_question("?x", false));
    }

    #[test]
    fn invalid_combinations_fall_back_to_defaults() {
        let same = ModeKeys {
            expression: 'v',
            question: 'v',
            question_mark: true,
        };
        assert!(!same.is_valid());
        assert_eq!(
            same.sanitized(),
            ModeKeys {
                question_mark: true,
                ..ModeKeys::default()
            }
        );
        let pinyin_initial = ModeKeys {
            expression: 'v',
            question: 'z',
            question_mark: false,
        };
        assert_eq!(pinyin_initial.sanitized(), ModeKeys::default());
        let swapped = ModeKeys {
            expression: 'i',
            question: 'v',
            question_mark: false,
        };
        assert!(swapped.is_valid());
        assert!(swapped.is_question("v4e00", false));
    }

    #[test]
    fn deserializes_from_single_character_strings() {
        let keys: ModeKeys =
            toml::from_str("expression = \"i\"\nquestion = \"u\"\nquestion_mark = true\n").unwrap();
        assert_eq!(keys.expression, 'i');
        assert_eq!(keys.question, 'u');
        assert!(keys.question_mark);
        let old: ModeKeys = toml::from_str("expression = \"v\"\nquestion = \"u\"\n").unwrap();
        assert!(!old.question_mark);
    }

    #[test]
    fn disabling_question_or_expression_via_empty_string_is_valid() {
        // #1353：允许把问字或表达式字母入口设为空串 "" 关闭，避免拦截 u / v / i 开头英文词
        let no_question: ModeKeys =
            toml::from_str("expression = \"v\"\nquestion = \"\"\n").unwrap();
        assert!(no_question.is_valid());
        assert_eq!(no_question.sanitized(), no_question);
        assert_eq!(no_question.question, ModeKeys::DISABLED);
        assert!(no_question.is_expression("v1+2", false));
        assert!(!no_question.is_question("unfortunately", false));
        assert!(!no_question.shifted().is_question("Unfortunate", false));

        let both_off: ModeKeys =
            toml::from_str("expression = \"\"\nquestion = \"off\"\nquestion_mark = true\n")
                .unwrap();
        assert!(both_off.is_valid());
        assert_eq!(both_off.expression, ModeKeys::DISABLED);
        assert_eq!(both_off.question, ModeKeys::DISABLED);
        assert!(!both_off.is_expression("very", false));
        assert!(!both_off.is_question("update", false));
        assert!(both_off.is_question("?sangemu", false));
        assert_eq!(ModeKeys::key_string(ModeKeys::DISABLED), "");
        assert_eq!(ModeKeys::key_string('u'), "u");

        let serialized = toml::to_string(&no_question).unwrap();
        let roundtrip: ModeKeys = toml::from_str(&serialized).unwrap();
        assert_eq!(roundtrip, no_question);
    }
}
