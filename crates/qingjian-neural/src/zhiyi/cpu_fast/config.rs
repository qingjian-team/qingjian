//! 知意模型包 `config.json` 里 CPU 快路径要读的字段。

use std::collections::HashMap;

use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Config {
    pub(super) encoder: EncoderConfig,
    pub(super) head: HeadConfig,
    #[serde(default)]
    pub(super) prefix_mask: bool,
    #[serde(default)]
    pub(super) shared_head: bool,
    #[serde(default)]
    pub(super) compact: bool,
    #[serde(default)]
    pub(super) tokens: TokensConfig,
    #[serde(default)]
    pub(super) ngram: Option<NGramConfig>,
    #[serde(default)]
    pub(super) q4_0: HashMap<String, Vec<usize>>,
}

#[derive(Deserialize)]
pub(super) struct EncoderConfig {
    pub(super) layer_types: Vec<String>,
    pub(super) hidden_size: usize,
    pub(super) intermediate_size: usize,
    #[serde(default)]
    pub(super) head_count: usize,
    #[serde(default = "default_window")]
    pub(super) sliding_window: usize,
    #[serde(default = "default_rope_theta")]
    pub(super) rope_theta: f64,
    #[serde(default = "default_eps")]
    pub(super) layer_norm_epsilon: f32,
}

#[derive(Deserialize)]
pub(super) struct HeadConfig {
    pub(super) block_count: usize,
    #[serde(default = "default_eps")]
    pub(super) layer_norm_epsilon: f32,
}

#[derive(Deserialize)]
pub(super) struct TokensConfig {
    #[serde(default = "default_sep")]
    pub(super) sep: u32,
}

impl Default for TokensConfig {
    fn default() -> Self {
        Self { sep: default_sep() }
    }
}

#[derive(Deserialize)]
pub(super) struct NGramConfig {
    pub(super) rows: i64,
}

pub(super) fn default_window() -> usize {
    64
}
pub(super) fn default_rope_theta() -> f64 {
    160_000.0
}
pub(super) fn default_eps() -> f32 {
    1e-5
}
pub(super) fn default_sep() -> u32 {
    1
}
