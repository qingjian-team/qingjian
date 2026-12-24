//! 知意各代模型的参数档案：按模型身份独立配置融合系数与上下文上限，
//! 支持模型目录里的可选 `qingjian_profile.json` 覆盖，确保调优 A 模型绝不影响 B 模型。

use std::path::Path;

use qingjian_core::ChoiceProfile;
use serde::Deserialize;

/// 模型目录里可选的覆盖文件（存在则合并到内置档案上）。
const SIDECAR_FILE: &str = "qingjian_profile.json";

/// 可识别的知意模型族；每族各自独立维护一份 [`ChoiceProfile`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ModelFamily {
    LongL12,
    Feather1121,
    Feather1127,
    FeatherE25M,
    MlFlash,
    MlPumpkin,
    Unknown {
        compact: bool,
        context_tokens: usize,
    },
}

#[derive(Deserialize, Default)]
struct ConfigProbe {
    #[serde(default)]
    name: String,
    #[serde(default)]
    compact: bool,
    #[serde(default)]
    choice_only: bool,
    #[serde(default)]
    choice_context_tokens: usize,
    #[serde(default)]
    ngram: Option<serde_json::Value>,
}

#[derive(Deserialize, Default)]
struct OnnxConfigProbe {
    #[serde(default)]
    training: OnnxTrainingProbe,
}

#[derive(Deserialize, Default)]
struct OnnxTrainingProbe {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize, Default)]
struct ProfileOverride {
    model_scale: Option<f64>,
    lm_weight: Option<f64>,
    phrase_weight: Option<f64>,
    rank_weight: Option<f64>,
    sentence_terms_scale: Option<f64>,
    sentence_rank_scale: Option<f64>,
    short_sentence_rank_scale: Option<f64>,
    english_rank_weight: Option<f64>,
    emission_weight: Option<f64>,
    emission_floor: Option<f64>,
    altered_emission: Option<f64>,
    max_context_chars: Option<usize>,
}

impl ProfileOverride {
    fn apply(self, mut base: ChoiceProfile) -> ChoiceProfile {
        if let Some(v) = self.model_scale {
            base.model_scale = v;
        }
        if let Some(v) = self.lm_weight {
            base.lm_weight = v;
        }
        if let Some(v) = self.phrase_weight {
            base.phrase_weight = v;
        }
        if let Some(v) = self.rank_weight {
            base.rank_weight = v;
        }
        if let Some(v) = self.sentence_terms_scale {
            base.sentence_terms_scale = v;
        }
        if let Some(v) = self.sentence_rank_scale {
            base.sentence_rank_scale = Some(v);
        }
        if let Some(v) = self.short_sentence_rank_scale {
            base.short_sentence_rank_scale = Some(v);
        }
        if let Some(v) = self.english_rank_weight {
            base.english_rank_weight = v;
        }
        if let Some(v) = self.emission_weight {
            base.emission_weight = v;
        }
        if let Some(v) = self.emission_floor {
            base.emission_floor = v;
        }
        if let Some(v) = self.altered_emission {
            base.altered_emission = v;
        }
        if let Some(v) = self.max_context_chars {
            base.max_context_chars = v;
        }
        base
    }
}

/// 解析模型目录对应的最终 [`ChoiceProfile`]：先识别模型族取内置档案，再套用可选 `qingjian_profile.json`。
pub(super) fn resolve(
    dir: &Path,
    vocab_compact: bool,
    vocab_context_tokens: usize,
) -> (ModelFamily, ChoiceProfile) {
    let family = detect_family(dir, vocab_compact, vocab_context_tokens);
    let mut profile = builtin_profile(family);
    let sidecar = dir.join(SIDECAR_FILE);
    if sidecar.is_file() {
        match std::fs::read_to_string(&sidecar)
            .ok()
            .and_then(|text| serde_json::from_str::<ProfileOverride>(&text).ok())
        {
            Some(over) => profile = over.apply(profile),
            None => {
                tracing::warn!(path = %sidecar.display(), "ignoring unparsable model profile override")
            }
        }
    }
    (family, profile)
}

fn detect_family(dir: &Path, vocab_compact: bool, vocab_context_tokens: usize) -> ModelFamily {
    let config: Option<ConfigProbe> = std::fs::read_to_string(dir.join("config.json"))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    let onnx_name: String = std::fs::read_to_string(dir.join("rl_agent_config.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<OnnxConfigProbe>(&text).ok())
        .map(|probe| probe.training.name)
        .unwrap_or_default();

    let name = config
        .as_ref()
        .map(|c| c.name.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(onnx_name.as_str())
        .to_ascii_lowercase();
    let compact = vocab_compact || config.as_ref().is_some_and(|c| c.compact);
    let choice_only = config.as_ref().is_some_and(|c| c.choice_only);
    let has_ngram = config.as_ref().is_some_and(|c| c.ngram.is_some());
    let context_tokens = config
        .as_ref()
        .map(|c| c.choice_context_tokens)
        .filter(|&n| n > 0)
        .or_else(|| (vocab_context_tokens > 0).then_some(vocab_context_tokens))
        .unwrap_or(128);

    if name.contains("pumpkin") {
        ModelFamily::MlPumpkin
    } else if name.contains("flash") {
        ModelFamily::MlFlash
    } else if name.contains("feather") {
        if choice_only || name.contains("e25m") {
            ModelFamily::FeatherE25M
        } else if has_ngram || name.contains("1127") {
            ModelFamily::Feather1127
        } else {
            ModelFamily::Feather1121
        }
    } else if name.contains("long-l12") || name.contains("1.4v2") {
        ModelFamily::LongL12
    } else if compact {
        if has_ngram {
            ModelFamily::Feather1127
        } else {
            ModelFamily::Feather1121
        }
    } else {
        ModelFamily::Unknown {
            compact,
            context_tokens,
        }
    }
}

fn builtin_profile(family: ModelFamily) -> ChoiceProfile {
    match family {
        ModelFamily::LongL12 => ChoiceProfile::default(),
        ModelFamily::Feather1121 => ChoiceProfile {
            emission_weight: 0.4,
            ..ChoiceProfile::default()
        },
        ModelFamily::Feather1127 => ChoiceProfile {
            emission_weight: 0.4,
            sentence_terms_scale: 0.3,
            ..ChoiceProfile::default()
        },
        ModelFamily::FeatherE25M => ChoiceProfile {
            emission_weight: 0.4,
            sentence_terms_scale: 0.45,
            sentence_rank_scale: Some(0.12),
            short_sentence_rank_scale: Some(0.7),
            ..ChoiceProfile::default()
        },
        ModelFamily::MlFlash => ChoiceProfile::default(),
        ModelFamily::MlPumpkin => ChoiceProfile {
            sentence_terms_scale: 0.3,
            max_context_chars: 256,
            ..ChoiceProfile::default()
        },
        ModelFamily::Unknown {
            compact,
            context_tokens,
        } => ChoiceProfile {
            emission_weight: if compact { 0.4 } else { 0.5 },
            max_context_chars: context_tokens.clamp(32, 256),
            ..ChoiceProfile::default()
        },
    }
}
