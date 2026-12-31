use qingjian_download::Package;
use serde::{Deserialize, Serialize};

use crate::{Mirror, notes};

/// 查到的新版本，够菜单和「关于」页显示用。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Available {
    pub version: String,

    /// 索引里的渠道：`alpha` / `beta` / `rc` / `stable`。
    pub channel: String,

    pub date: String,

    /// 更新日志，一行一条。
    pub notes: Vec<String>,

    /// 匹配当前平台与 CPU 的安装包下载链接；旧缓存里缺省为空。
    #[serde(default)]
    pub url: String,

    /// 能在程序里直接下载安装的包；索引条目不全或旧缓存里为 `None`。
    #[serde(default)]
    pub package: Option<Package>,

    /// 备用镜像链接（如网盘）；旧缓存里缺省为空。
    #[serde(default)]
    pub mirrors: Vec<Mirror>,
}

impl Available {
    /// 更新日志按 `platform`（[`crate::Target::platform`]）排好先后，本平台的在前，致谢不列。
    pub fn notes_for(&self, platform: &str) -> Vec<&str> {
        notes::for_platform(&self.notes, platform)
    }
}
