//! 气泡所属业务语义（决定抬手选中后执行的操作）。

/// 气泡所属业务语义（决定抬手选中后执行的操作）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceKind {
    /// 按键长按字符/符号选择（经 `apply_key_choice` 走字母入组句或全半角标点转换）。
    KeyText,

    /// 符号/表情面板长按变体选择（如 Emoji 肤色，走目录提交与常用记录）。
    CatalogItem { is_symbol: bool },

    /// 语言键竖排选择（按 `InputLanguage::ALL[index]` 切换输入语言）。
    Language,

    /// 候选词长按气泡：前 `sense_count` 项提交对应译文，末项执行遗忘/删除候选。
    Candidate {
        candidate_index: usize,
        sense_count: usize,
    },
}
