//! 拖删记账里的一格。

/// 拖删记的一格：删掉的文字，以及它当初是不是组句里的拼音。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::keyboard) struct DeletedStep {
    pub(in crate::keyboard) text: String,
    pub(in crate::keyboard) composing: bool,
}
