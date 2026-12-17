//! 一次触摸事件或定时器 tick 的返回结果：供薄壳立即触发震动、执行文本命令、安排重画与下次 tick。

use crate::session::ShellCommand;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TouchOutcome {
    /// 是否应由薄壳立即触发点按触觉反馈（不等待位图渲染完成）。
    pub haptic: bool,

    /// 是否触发长按档触觉反馈（长按气泡、进入光标拖动、长按空格进语音等，比普通敲键略重）。
    pub haptic_hold: bool,

    /// 画面是否有可见变化，需要调用 `render()` 刷新位图。
    pub needs_render: bool,

    /// 需要薄壳顺序执行的系统文本/输入法命令。
    pub commands: Vec<ShellCommand>,

    /// 下一次需要调用 `on_tick` 的等待毫秒数；`None` 表示可休眠不唤醒。
    pub next_tick_ms: Option<u64>,
}
