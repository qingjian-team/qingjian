//! 错音纠错表解析错误。

/// 错音纠错表里读不懂的一行。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("misreading table line {line}: {reason}")]
pub struct MisreadingLineError {
    /// 从 1 开始的行号。
    pub line: usize,

    /// 出错原因。
    pub reason: String,
}
