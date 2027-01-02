//! 分体键盘开关模式。

/// 自动分体生效的最小容器逻辑宽度（点 / dp）。
pub const SPLIT_AUTO_MIN_WIDTH_PT: f32 = 600.0;

/// 分体键盘开关模式（与壳层设置 `split_mode` 一一对应）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SplitMode {
    /// 始终关闭分体（共享库默认值，未接入分体设置的宿主保持标准布局）。
    #[default]
    Off,

    /// 容器宽度达到 `SPLIT_AUTO_MIN_WIDTH_PT` 时自动开启分体（平板 / 折叠屏展开态 / 横屏）。
    Auto,

    /// 始终开启分体（窄屏也强制分体）。
    Always,
}

impl SplitMode {
    /// 从 FFI / JNI 整数编码还原模式，越界值回退为 `Off`。
    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => Self::Off,
            1 => Self::Auto,
            2 => Self::Always,
            _ => Self::Off,
        }
    }

    /// 写回壳层设置的字符串值。
    pub fn setting_value(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Auto => "AUTO",
            Self::Always => "ALWAYS",
        }
    }

    /// 在给定容器逻辑宽度下分体是否生效。
    pub fn is_active(self, width_pt: f32) -> bool {
        match self {
            Self::Off => false,
            Self::Auto => width_pt >= SPLIT_AUTO_MIN_WIDTH_PT,
            Self::Always => true,
        }
    }

    /// 工具栏 / 面板快捷切换：当前生效则关闭，否则宽屏切回 `Auto`、窄屏切到 `Always`。
    pub fn quick_toggle(self, width_pt: f32) -> Self {
        if self.is_active(width_pt) {
            Self::Off
        } else if width_pt >= SPLIT_AUTO_MIN_WIDTH_PT {
            Self::Auto
        } else {
            Self::Always
        }
    }
}
