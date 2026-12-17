//! 不经句柄的请求是哪一种，决定正文怎么解析。

use qingjian_core::{PredictionKind, PredictionRequest};

/// 不经句柄的请求是哪一种。
pub(super) enum TaskKind {
    /// 快捷翻译：正文按翻译回复解析出译文。
    Translate(Box<PredictionRequest>),

    /// 测试连接：有正文就算通，正文原样给宿主。
    ConnectionTest,
}

impl TaskKind {
    /// 组一条翻译请求；`source` 与 `target` 相同时不发 `source`。
    pub(super) fn translate_request(
        text: &str,
        source: &str,
        target: &str,
    ) -> Box<PredictionRequest> {
        let (source, target) = (source.trim(), target.trim());
        Box::new(PredictionRequest {
            sequence: 0,
            manual: true,
            kind: PredictionKind::Translate,
            before: String::new(),
            after: String::new(),
            pinyin: String::new(),
            letters: String::new(),
            syllables: 0,
            candidates: Vec::new(),
            guess: String::new(),
            max_items: 0,
            want_sentence: false,
            text: text.to_owned(),
            source_language: if source == target { "" } else { source }.to_owned(),
            target_language: target.to_owned(),
        })
    }
}
