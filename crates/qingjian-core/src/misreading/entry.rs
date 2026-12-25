//! 错音纠错表中的单条记录。

use crate::candidate::CharReading;

/// 一条「误读拼音 → 正词 + 正音标注」记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MisreadingEntry {
    /// 规范词文本（简体）。
    pub word: String,

    /// 无调误读音节序列（如 `["teng", "man"]`）。
    pub wrong_syllables: Vec<String>,

    /// 无调正确音节序列（用于查主词库静态词频，如 `["teng", "wan"]`）。
    pub correct_syllables: Vec<String>,

    /// 读错字的 0-based 字符位置与规范带调正音（支持单字或多字同错）。
    pub marks: Vec<CharReading>,
}
