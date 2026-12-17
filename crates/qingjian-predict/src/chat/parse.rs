//! 正文解析成结果：联想 / 问字 / 翻译的 [`Reply`]，释义兜底的 [`FilledGloss`]。

use qingjian_core::{FilledGloss, Language, PredictionRequest};

use crate::gloss::prompt as gloss_prompt;
use crate::prompt::{self, Reply};

/// 联想、问字或翻译的正文解析成结果；解析不了得空结果。
pub fn prediction_reply(content: &str, request: &PredictionRequest) -> Reply {
    prompt::parse_reply(content, request)
}

/// 释义兜底的正文解析成结果，只收请求过的词；解析不了得空。
pub fn gloss_reply(content: &str, language: Language, words: &[String]) -> Vec<FilledGloss> {
    gloss_prompt::parse_reply(content, language, words)
}
