//! 整句解码器的词表：哪些词元能写（简体汉字与结尾），每个音节允许哪些字。

use std::collections::HashMap;
use std::path::Path;

use serde::Deserialize;

use crate::NeuralError;
use crate::zhiyi::read_json;

#[derive(Deserialize)]
struct VocabFile {
    units: Vec<String>,
    chars: Vec<String>,
    #[serde(default)]
    readings: HashMap<String, Vec<String>>,
    #[serde(default)]
    ml: MultilingualVocab,
}

#[derive(Deserialize, Default)]
struct MultilingualVocab {
    /// 字表开头这么多个是简体用字，后面是繁体等；0 是整张表都算。
    #[serde(default)]
    old_chars: usize,
}

#[derive(Deserialize)]
struct TokenizerFile {
    model: TokenizerModel,
}

#[derive(Deserialize)]
struct TokenizerModel {
    vocab: Vec<(String, f64)>,
}

/// 能写进整句的一个词元。
pub(super) struct ComposeToken {
    /// 分词器里的编号，下一步查嵌入用。
    pub id: u32,

    pub text: String,

    /// 每个字在字表里的下标；结尾是空的。
    pub chars: Vec<u16>,
}

/// 一个音节允许写的字。
pub(super) struct AllowedChars {
    /// 按字表下标查。
    pub mask: Vec<bool>,

    pub list: Vec<u16>,
}

/// 能写的词元，下标就是读出矩阵的行号。
pub(super) struct ComposeVocab {
    pub tokens: Vec<ComposeToken>,

    /// 结尾在 `tokens` 里的下标。
    pub end: usize,

    /// 首字的字表下标 → 以它开头的词元。
    pub by_first_char: Vec<Vec<u32>>,

    token_ids: Vec<usize>,

    /// 单元号 → `f:zhong`（敲全）/ `p:zh`（没敲全）。
    units: Vec<String>,

    /// 音节 → 读这个音的简体字。
    readings: HashMap<String, Vec<u16>>,

    num_chars: usize,
}

impl ComposeVocab {
    pub fn load(dir: &Path, end_id: usize) -> Result<Self, NeuralError> {
        let vocab: VocabFile = read_json(&dir.join("unified_vocab.json"))?;
        let tokenizer: TokenizerFile = read_json(&dir.join("tokenizer.json"))?;

        let num_chars = match vocab.ml.old_chars {
            0 => vocab.chars.len(),
            n => n.min(vocab.chars.len()),
        };
        let char_index: HashMap<char, u16> = vocab.chars[..num_chars]
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((s.chars().next()?, i as u16)))
            .collect();

        let mut readings: HashMap<String, Vec<u16>> = HashMap::new();
        for (text, syllables) in &vocab.readings {
            let Some(&index) = text.chars().next().and_then(|c| char_index.get(&c)) else {
                continue;
            };
            for syllable in syllables {
                readings.entry(syllable.clone()).or_default().push(index);
            }
        }

        let mut tokens: Vec<ComposeToken> = Vec::new();
        let mut by_first_char = vec![Vec::new(); num_chars];
        let mut end = None;
        for (id, (piece, _)) in tokenizer.model.vocab.into_iter().enumerate() {
            let row = tokens.len();
            if id == end_id {
                end = Some(row);
                tokens.push(ComposeToken {
                    id: id as u32,
                    text: String::new(),
                    chars: Vec::new(),
                });
                continue;
            }
            let text: String = piece.chars().filter(|&c| c != '▁' && c != ' ').collect();
            let chars: Option<Vec<u16>> =
                text.chars().map(|c| char_index.get(&c).copied()).collect();
            let Some(chars) = chars.filter(|chars| !chars.is_empty()) else {
                continue;
            };
            by_first_char[chars[0] as usize].push(row as u32);
            tokens.push(ComposeToken {
                id: id as u32,
                text,
                chars,
            });
        }

        Ok(Self {
            token_ids: tokens.iter().map(|token| token.id as usize).collect(),
            tokens,
            end: end.ok_or(NeuralError::Corrupt("end token missing from tokenizer"))?,
            by_first_char,
            units: vocab.units,
            readings,
            num_chars,
        })
    }

    /// 每行对应的分词器编号，造读出矩阵用。
    pub fn token_ids(&self) -> &[usize] {
        &self.token_ids
    }

    /// 单元号 `unit` 的音节允许写哪些字；不是音节的单元一个字也不许。
    pub fn allowed(&self, unit: u32) -> AllowedChars {
        let mut mask = vec![false; self.num_chars];
        let mut allow = |chars: &[u16]| {
            for &c in chars {
                mask[c as usize] = true;
            }
        };
        match self
            .units
            .get(unit as usize)
            .and_then(|u| u.split_once(':'))
        {
            Some(("f", syllable)) => {
                if let Some(chars) = self.readings.get(syllable) {
                    allow(chars);
                }
            }
            Some(("p", prefix)) => {
                for (syllable, chars) in &self.readings {
                    if syllable.starts_with(prefix) {
                        allow(chars);
                    }
                }
            }
            _ => {}
        }
        let list = (0..self.num_chars as u16)
            .filter(|&c| mask[c as usize])
            .collect();
        AllowedChars { mask, list }
    }
}
