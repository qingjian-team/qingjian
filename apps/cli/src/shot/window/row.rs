//! 候选窗里的一行。

/// 候选窗的一行。
#[derive(serde::Serialize)]
pub struct WindowRow {
    /// 序号。
    pub index: String,

    /// 候选词。
    pub text: String,

    /// 译文各段：文字与色调（gloss / fresh / faint / pos / separator / code）。
    pub annotation: Vec<(String, &'static str)>,

    /// 云端候选。
    pub cloud: bool,
}
