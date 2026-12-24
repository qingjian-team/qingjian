use serde::{Deserialize, Serialize};

use super::Asset;

/// 网盘等备用下载镜像（来自 CHANGELOG 的「网盘：」一行）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mirror {
    pub name: String,

    pub url: String,
}

/// 索引里的一个版本。
#[derive(Debug, Clone, Deserialize)]
pub struct Release {
    pub version: String,

    #[serde(default)]
    pub date: String,

    /// `alpha` / `beta` / `rc` / `stable`。
    pub channel: String,

    /// 更新日志，一行一条。
    #[serde(default)]
    pub notes: Vec<String>,

    /// 网盘等备用镜像链接。
    #[serde(default)]
    pub mirrors: Vec<Mirror>,

    #[serde(default)]
    pub assets: Vec<Asset>,
}
