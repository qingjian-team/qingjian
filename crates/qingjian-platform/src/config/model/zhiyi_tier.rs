use qingjian_core::ChoiceTier;
use serde::{Deserialize, Serialize};

use crate::i18n::tr;

/// 知意的档位：比的候选越多、看的前文越长，挑得越准，也越费电；`Auto` 按电源与低电量模式自动切换。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ZhiyiTier {
    Auto,
    Saver,
    #[default]
    Balanced,
    Accurate,
}

impl ZhiyiTier {
    /// 全部取值，支持按电源自动切档的平台按这个顺序列出。
    pub const ALL: [Self; 4] = [Self::Auto, Self::Saver, Self::Balanced, Self::Accurate];

    /// 手动三档，尚未接电源检测的平台只列出这三项。
    pub const MANUAL: [Self; 3] = [Self::Saver, Self::Balanced, Self::Accurate];

    /// 配置文件里的写法。
    pub fn key(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Saver => "saver",
            Self::Balanced => "balanced",
            Self::Accurate => "accurate",
        }
    }

    /// 界面上的名字。
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => tr("zhiyi_tier.auto"),
            Self::Saver => tr("zhiyi_tier.saver"),
            Self::Balanced => tr("zhiyi_tier.balanced"),
            Self::Accurate => tr("zhiyi_tier.accurate"),
        }
    }

    /// 结合当前供电状态解析最终档位：自动档下插电走准确、电池走均衡、系统低电量模式走省电。
    pub fn resolve(self, on_battery: bool, low_power_mode: bool) -> ChoiceTier {
        match self {
            Self::Auto => {
                if low_power_mode {
                    ChoiceTier::Saver
                } else if on_battery {
                    ChoiceTier::Balanced
                } else {
                    ChoiceTier::Accurate
                }
            }
            Self::Saver => ChoiceTier::Saver,
            Self::Balanced => ChoiceTier::Balanced,
            Self::Accurate => ChoiceTier::Accurate,
        }
    }

    /// 不感知供电状态时的确定性映射（CLI 回放与兜底路径）：自动档按均衡算。
    pub fn choice_tier(self) -> ChoiceTier {
        match self {
            Self::Auto | Self::Balanced => ChoiceTier::Balanced,
            Self::Saver => ChoiceTier::Saver,
            Self::Accurate => ChoiceTier::Accurate,
        }
    }
}
