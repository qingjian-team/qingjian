//! 一次「组句中翻译高亮候选」：从触发到译文插进候选窗。
#[derive(Debug, Clone)]
pub struct HighlightTranslationJob {
    /// 请求序号，结果回来时据此识别；序号对不上（用户又输入了）就丢弃。
    pub sequence: u64,

    /// 触发时的拼音作用域；译文回来时若作用域变了就不插，免得张冠李戴。
    pub scope: String,

    /// 被翻译的原文（高亮候选文本），用于在候选窗里标出这是它的译文。
    pub source_text: String,
}
