//! 任务栏「中 / 英」图标右键菜单的弹出参数：坐标与各项勾选状态。

/// 任务栏「中 / 英」图标右键菜单的展示数据，由 Router 汇总后交给 [`super::StatusSink`]。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IndicatorMenu {
    /// 弹出位置（屏幕物理像素坐标）。
    pub point: (i32, i32),

    /// 当前是否处于英文模式。
    pub english: bool,

    /// 内置英文模式开关是否启用；关着时「英文」项置灰。
    pub english_enabled: bool,

    /// 当前模式下的全角标点是否启用。
    pub full_width: bool,

    /// 悬浮状态条是否显示。
    pub status_bar: bool,

    /// 是否查到了新版本，决定是否露出「有新版本，前往下载…」。
    pub update_available: bool,
}
