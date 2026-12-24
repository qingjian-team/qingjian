use serde::{Deserialize, Serialize};

/// 更新渠道。与桌面配置 `qingjian_platform::UpdateChannel` 同名同义。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// 只看正式版。
    #[default]
    Stable,

    /// 正式版与测试版（alpha / beta / rc）里最新的那个。
    Beta,
}

impl Channel {
    /// 配置文件 / 选项里的写法。
    pub fn key(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Beta => "beta",
        }
    }

    /// 按字符串解析，不认识的回退正式版。
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "beta" => Self::Beta,
            _ => Self::Stable,
        }
    }

    /// 索引里标着 `release_channel` 的版本在这个渠道里看不看得到。
    pub fn includes(self, release_channel: &str) -> bool {
        match self {
            Self::Stable => release_channel == "stable",
            Self::Beta => true,
        }
    }
}

/// 检查更新开关与渠道。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckConfig {
    pub check: bool,
    pub channel: Channel,
}

impl Default for CheckConfig {
    fn default() -> Self {
        Self {
            check: true,
            channel: Channel::default(),
        }
    }
}

#[cfg(feature = "platform")]
impl From<qingjian_platform::UpdateChannel> for Channel {
    fn from(channel: qingjian_platform::UpdateChannel) -> Self {
        match channel {
            qingjian_platform::UpdateChannel::Stable => Self::Stable,
            qingjian_platform::UpdateChannel::Beta => Self::Beta,
        }
    }
}

#[cfg(feature = "platform")]
impl From<&qingjian_platform::UpdateConfig> for CheckConfig {
    fn from(config: &qingjian_platform::UpdateConfig) -> Self {
        Self {
            check: config.check,
            channel: config.channel.into(),
        }
    }
}
