//! 常用语页的一张卡片。

/// 常用语单条展示快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhraseCard {
    /// 在 `PhraseBook` 全量列表中的索引（用于置顶与删除）。
    pub global_index: usize,

    /// 常用语正文。
    pub text: String,

    /// 所属分组名。
    pub group: String,

    /// 可选输入码。
    pub code: String,
}
