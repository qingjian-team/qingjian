//! 形码词语联想的显示与上屏内容。

/// 完整显示词、五笔编码与需要追加的文字。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeCompletion {
    /// 词库里的完整词，用于区分显示结果相同的词条。
    pub source: String,

    pub text: String,

    pub code: String,

    pub suffix: String,

    /// 词库原文中待追加的部分，供成功上屏后的下一次查询使用。
    pub source_suffix: String,
}
