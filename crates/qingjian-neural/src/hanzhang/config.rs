use std::path::Path;

use serde::Deserialize;

use crate::NeuralError;

/// 维度上限。真模型离得远：通变 4~8 层、`n_embd` 256~512、上下文 128~512。
/// 超过上限的 `config.json` 只可能来自坏文件或被改过的包，按损坏处理。
const MAX_VOCAB: usize = 1 << 21;
const MAX_LAYER: usize = 128;
const MAX_EMBD: usize = 8192;
const MAX_CONTEXT: usize = 8192;

/// 模型结构，来自导出目录的 `config.json`（训练脚本 `common.py::ModelConfig` 原样写出）。
#[derive(Debug, Clone, Deserialize)]
pub struct ModelConfig {
    /// 字表大小。
    pub vocab_size: usize,

    /// 层数。
    pub n_layer: usize,

    /// 隐层宽度。
    pub n_embd: usize,

    /// 注意力头数。
    pub n_head: usize,

    /// 最长上下文（token 数），位置嵌入的行数。
    pub context: usize,

    /// 缺省为旧版通变的按键序列。
    #[serde(default)]
    pub(super) input_spec: InputSpec,
}

impl ModelConfig {
    /// 解析 `config.json` 的正文；`path` 只用来报错。
    pub(crate) fn from_json(text: &str, path: &Path) -> Result<Self, NeuralError> {
        let config: Self = serde_json::from_str(text).map_err(|source| NeuralError::Json {
            path: path.to_owned(),
            source,
        })?;
        config.validate()?;
        Ok(config)
    }

    /// 维度得自洽、得有上限。
    ///
    /// `n_head` 是 0 会在注意力里除零 panic；`n_layer` 给个十亿，`Vec::with_capacity` 直接分配失败 abort
    /// —— 这两种都不是「加载失败」，而是把整个进程带走。所以先在这里挡掉。
    fn validate(&self) -> Result<(), NeuralError> {
        if self.n_head == 0 {
            return Err(NeuralError::Corrupt("config n_head is zero"));
        }
        if self.n_embd == 0 || self.n_embd > MAX_EMBD {
            return Err(NeuralError::Corrupt("config n_embd out of range"));
        }
        if !self.n_embd.is_multiple_of(self.n_head) {
            return Err(NeuralError::Corrupt(
                "config n_embd is not a multiple of n_head",
            ));
        }
        if self.n_layer == 0 || self.n_layer > MAX_LAYER {
            return Err(NeuralError::Corrupt("config n_layer out of range"));
        }
        if self.context == 0 || self.context > MAX_CONTEXT {
            return Err(NeuralError::Corrupt("config context out of range"));
        }
        if self.vocab_size == 0 || self.vocab_size > MAX_VOCAB {
            return Err(NeuralError::Corrupt("config vocab_size out of range"));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(json: &str) -> Result<ModelConfig, NeuralError> {
        ModelConfig::from_json(json, Path::new("config.json"))
    }

    #[test]
    fn accepts_a_normal_model() {
        let parsed = config(
            r#"{"vocab_size": 12000, "n_layer": 6, "n_embd": 384, "n_head": 6, "context": 256}"#,
        )
        .unwrap();
        assert_eq!(parsed.n_layer, 6);
    }

    #[test]
    fn rejects_dimensions_that_would_kill_the_process() {
        // 除零
        assert!(
            config(
                r#"{"vocab_size": 12000, "n_layer": 6, "n_embd": 384, "n_head": 0, "context": 256}"#
            )
            .is_err()
        );
        // 分配失败（Vec::with_capacity(n_layer)）
        assert!(config(r#"{"vocab_size": 12000, "n_layer": 1000000000, "n_embd": 384, "n_head": 6, "context": 256}"#).is_err());
        // 头数除不尽隐层宽度
        assert!(
            config(
                r#"{"vocab_size": 12000, "n_layer": 6, "n_embd": 384, "n_head": 5, "context": 256}"#
            )
            .is_err()
        );
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub(super) struct InputSpec {
    #[serde(default)]
    pub input_format: String,

    #[serde(default)]
    pub context_chars: usize,

    #[serde(default)]
    pub input_modes: bool,
}

impl InputSpec {
    pub fn uses_context(&self) -> bool {
        self.input_format == "p2c-context-v1"
    }
}
