use serde::{Deserialize, Serialize};

/// 任务栏「中 / 英」图标发往 Server 的指令：弹出右键菜单或直接触发对应动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IndicatorCommand {
    /// 翻转当前模式的全角标点，与悬浮条上点「，。」一样。
    TogglePunctuation,

    /// 显示 / 隐藏悬浮状态条（`[status_bar] enabled`）。
    ToggleStatusBar,

    /// 打开设置程序。DLL 可能在 UWP 沙箱里起不了进程，交给 Server 起。
    OpenSettings,

    /// 打开旧版设置程序（`qingjian-settings-legacy.exe`，留一个版本作回退），同样交给 Server。
    OpenLegacySettings,

    /// 查到新版本时菜单里的「有新版本」：打开设置的「关于」页，同样交给 Server。
    OpenDownload,

    /// 打开符号面板。
    OpenSymbolPanel,

    /// 在屏幕坐标 `(x, y)` 弹出任务栏「中 / 英」图标右键菜单。
    /// 由 Server 在自己进程的窗口与线程里弹出，避免在宿主（如 `explorer.exe` / `InputHost.dll`）
    /// UI 线程跑模态菜单循环引起崩溃或任务栏卡死（#1232 / #1219 / #1261）。
    ShowMenu { x: i32, y: i32 },
}

/// Server 随 [`super::ServerMessage::ModeSync`] 每一拍同步给 DLL 的指示器与面板状态。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndicatorState {
    /// 中文模式下标点转全角（`[general] full_width_punctuation`）。
    pub full_width_punctuation: bool,

    /// 英文模式下标点转全角（`[general] english_full_width_punctuation`）。
    pub english_full_width_punctuation: bool,

    /// 悬浮状态条开着（`[status_bar] enabled`）。
    pub status_bar: bool,

    /// 检查更新查到了新版本，菜单里露出「有新版本」。
    pub update_available: bool,

    /// 符号面板开着。从悬浮条打开时 DLL 靠这一拍得知，没在组句也把键交给 Server。
    pub symbol_panel: bool,
}
