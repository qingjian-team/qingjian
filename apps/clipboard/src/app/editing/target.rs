//! [`EditTarget`]：编辑页保存时要写回的对象。

/// 编辑页保存时写回的目标。
pub enum EditTarget {
    /// 剪贴板历史里的一条（按条目 id）。
    Clip(String),

    /// 新建一条常用语。
    NewPhrase,

    /// 已有常用语：只改正文，分组与输入码原样保留。
    Phrase {
        id: String,

        group: String,

        code: String,
    },
}
