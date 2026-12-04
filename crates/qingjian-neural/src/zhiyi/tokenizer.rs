//! 知意分词器统一入口：按 `tokenizer.json` 里的 `model.type` 自动选择 BPE（256k）或 Unigram（32k）。

use std::path::Path;

use serde::Deserialize;

use super::bpe::Bpe;
use super::unigram::Unigram;
use crate::NeuralError;

#[derive(Deserialize)]
struct Probe<'a> {
    #[serde(borrow)]
    model: ProbeModel<'a>,
}

#[derive(Deserialize)]
struct ProbeModel<'a> {
    #[serde(default, rename = "type")]
    kind: Option<&'a str>,
}

pub(super) enum Tokenizer {
    Bpe(Bpe),
    Unigram(Box<Unigram>),
}

impl Tokenizer {
    pub fn load(path: &Path) -> Result<Self, NeuralError> {
        let text = std::fs::read_to_string(path).map_err(|source| NeuralError::Io {
            path: path.to_owned(),
            source,
        })?;
        let probe: Probe = serde_json::from_str(&text).map_err(|source| NeuralError::Json {
            path: path.to_owned(),
            source,
        })?;
        if matches!(probe.model.kind, Some("Unigram")) {
            Ok(Self::Unigram(Box::new(Unigram::from_json(&text, path)?)))
        } else {
            Ok(Self::Bpe(Bpe::from_json(&text, path)?))
        }
    }

    pub fn encode(&self, text: &str) -> Vec<u32> {
        match self {
            Self::Bpe(bpe) => bpe.encode(text),
            Self::Unigram(uni) => uni.encode(text),
        }
    }

    pub fn encode_bare(&self, text: &str) -> Vec<u32> {
        match self {
            Self::Bpe(bpe) => bpe.encode_bare(text),
            Self::Unigram(uni) => uni.encode_bare(text),
        }
    }
}
