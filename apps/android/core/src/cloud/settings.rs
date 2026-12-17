//! 壳交过来的云端配置（JSON，含解好的密钥），转成联网预测的配置。

use serde::Deserialize;

use qingjian_mobile::cloud::{PREDICT_PACING, SLOTS, TIMEOUT, TRANSLATE_MIN_INTERVAL};
use qingjian_predict::PredictConfig;

/// 键盘设置里填的云端配置（Kotlin 解出密钥后整份交过来）。不派生 `Debug`，免得密钥被打进日志。
#[derive(Deserialize)]
pub struct CloudSettings {
    /// OpenAI 兼容接口地址（不含 `/chat/completions`）。
    pub base_url: String,

    pub model: String,

    pub api_key: String,

    /// 云联想与整句补全开着（且当前网络允许）；关着时只做显式的翻译请求。
    #[serde(default)]
    pub predict: bool,
}

impl CloudSettings {
    /// 候选整句翻译、生词本整句翻译全关；[`Self::predict`] 关着时联想与整句补全也关，只有显式的翻译请求会发出去。
    /// 开着时节奏与云端词个数是手机共用的那一档（`qingjian_mobile::cloud`）；防抖在 worker 里。
    pub fn predict_config(&self) -> PredictConfig {
        PredictConfig {
            enabled: true,
            automatic: self.predict,
            base_url: self.base_url.trim().to_owned(),
            model: self.model.trim().to_owned(),
            api_key: Some(self.api_key.trim().to_owned()),
            slots: if self.predict { SLOTS } else { 0 },
            sentence: self.predict,
            vocabulary_translation: false,
            timeout_ms: TIMEOUT.as_millis() as u64,
            debounce_ms: PREDICT_PACING.debounce.as_millis() as u64,
            min_interval_ms: if self.predict {
                PREDICT_PACING.min_interval.as_millis() as u64
            } else {
                TRANSLATE_MIN_INTERVAL.as_millis() as u64
            },
            ..PredictConfig::default()
        }
    }
}
