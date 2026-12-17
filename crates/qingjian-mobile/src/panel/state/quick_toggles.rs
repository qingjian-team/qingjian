//! 功能面板「键盘设置」页签展示的就地开关快照（与宿主 `Settings` 双向同步）。

/// 功能面板「键盘设置」页签展示的就地开关快照（与宿主 `Settings` 双向同步）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuickToggles {
    /// 按键震动（`Settings.KEY_HAPTIC`）。
    pub haptic: bool,

    /// 按键气泡（`Settings.KEY_POPUP`）。
    pub key_popup: bool,

    /// 全面屏适配（`Settings.KEY_FULLSCREEN`）。
    pub fullscreen_adapt: bool,

    /// 换语言时保留中文（`Settings.KEY_KEEP_CHINESE`）。
    pub keep_chinese: bool,

    /// 当前应用是否显示游戏键盘开关：`None` 不展示（如自身设置页/iOS），`Some(on)` 展示并指示开关态。
    pub game_keyboard: Option<bool>,
}

impl Default for QuickToggles {
    fn default() -> Self {
        Self {
            haptic: true,
            key_popup: true,
            fullscreen_adapt: true,
            keep_chinese: true,
            game_keyboard: None,
        }
    }
}
