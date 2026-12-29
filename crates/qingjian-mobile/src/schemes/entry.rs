//! 单条双拼或形码方案的列表展示项。

use serde::Serialize;

/// 返回给宿主 App 设置页的一条可选方案。
#[derive(Debug, Clone, Serialize)]
pub struct SchemeItem {
    /// 方案 id（配置存储值）。
    pub id: String,

    /// 界面展示名。
    pub label: String,

    /// 作者。
    pub author: String,

    /// 版本号。
    pub version: String,

    /// 简介。
    pub description: String,

    /// 许可证。
    pub license: String,

    /// 是否为内置/随包方案。
    pub builtin: bool,

    /// 是否允许用户在设置里删除。
    pub removable: bool,
}
