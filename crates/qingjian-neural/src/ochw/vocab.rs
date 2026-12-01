//! 字符表：类别下标 → 汉字。`char_index.json` 是 `{"chars": ["一", "乙", …]}`，下标即模型输出的类别号。

use std::path::Path;

use serde::Deserialize;

use crate::NeuralError;

/// 加载好的字符表。
pub(super) struct CharIndex {
    chars: Vec<String>,
}

#[derive(Deserialize)]
struct File {
    chars: Vec<String>,
}

pub(super) fn load(path: &Path) -> Result<CharIndex, NeuralError> {
    let text = std::fs::read_to_string(path)
        .map_err(|source| NeuralError::Io { path: path.to_owned(), source })?;
    let file: File = serde_json::from_str(&text)
        .map_err(|source| NeuralError::Json { path: path.to_owned(), source })?;
    Ok(CharIndex { chars: file.chars })
}

impl CharIndex {
    /// 类别下标对应的字符；表外的下标（不该出现）回 `None`。
    pub fn char_at(&self, index: usize) -> Option<char> {
        self.chars.get(index).and_then(|s| s.chars().next())
    }
}

/// 可上屏的手写候选字符：汉字 + 数字 + 大小写字母。
///
/// 上游 demo 只留汉字（`is_cjk`），但本项目的字表 7356 类里本来就含 0-9 / A-Z / a-z，
/// 模型也训练过这些类，手写数字字母是明确需求——只留汉字会把它们滤没（2026-12-01 的回归）。
/// 滤掉的是剩下的标点 / 运算符 / 制表符之类杂符号（字表表头 `?ABCDEFG...]~。’∨∑`），
/// 模型跑偏时这些会占满候选。
pub(super) fn is_usable(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(ch as u32,
            0x4E00..=0x9FFF   // CJK 基本区
            | 0x3400..=0x4DBF  // 扩展 A
            | 0x20000..=0x2A6DF // 扩展 B
            | 0x2A700..=0x2B73F // 扩展 C
            | 0x2B740..=0x2B81F // 扩展 D
            | 0x2B820..=0x2CEAF // 扩展 E
            | 0xF900..=0xFAFF   // 兼容汉字
            | 0x2F800..=0x2FA1F // 兼容扩展
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 下标取字() {
        let index = CharIndex {
            chars: ["一".to_owned(), "?".to_owned(), "A".to_owned()].to_vec(),
        };
        assert_eq!(index.char_at(0), Some('一'));
        assert_eq!(index.char_at(1), Some('?'));
        assert_eq!(index.char_at(3), None);
    }

    #[test]
    fn 汉字与数字字母可用() {
        for ch in ['一', '十', '口', '龘', '㐀', '0', '5', '9', 'A', 'Z', 'a', 'z'] {
            assert!(is_usable(ch), "{ch} 应可上屏");
        }
        // 字表那批杂符号：标点、运算符、制表符，不能占候选
        for ch in ['?', '}', '~', '。', '∨', '∑', '↖', '①', '㎝'] {
            assert!(!is_usable(ch), "{ch} 不该进候选");
        }
    }
}
