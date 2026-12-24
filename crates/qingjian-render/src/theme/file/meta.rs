//! 主题的元数据。

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Meta {
    /// 主题 id，也是主题目录名。
    pub(crate) id: String,

    /// 显示名。
    pub(crate) name: String,

    #[serde(default)]
    pub(crate) author: String,

    /// SPDX 许可证标识。
    #[serde(default)]
    pub(crate) license: String,

    /// 主题自己的版本号，如 `"1.0.0"`；从主题仓库下载的按它判断有没有更新。
    #[serde(default)]
    pub(crate) version: String,

    /// 能正确显示这个主题的最低青简版本，如 `"0.4.2"`；用到某一版才有的写法时要写。
    /// 不认识这个键的旧版青简照常读主题，所以它只能在导入时拦住版本太旧的青简。
    #[serde(default)]
    pub(crate) min_qingjian: Option<String>,

    /// 只有一种外观时写 `"light"` / `"dark"`，不再跟随外观设置切换（背景是浅色图片的主题配深色文字就看不清）。
    pub(crate) appearance: Option<LockedAppearance>,
}

/// 主题锁定的外观。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LockedAppearance {
    Light,

    Dark,
}
