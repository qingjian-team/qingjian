//! Shift 键状态：关闭、单次大写、双击锁定。

/// 双击 Shift 触发锁定的最大时间间隔（毫秒，与 Android `DOUBLE_TAP_MS` 对齐）。
const DOUBLE_TAP_MS: u64 = 380;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShiftState {
    /// 小写。
    #[default]
    Off,

    /// 单次大写：输入一个字母后自动回到 [`Self::Off`]。
    Once,

    /// 锁定大写：再次点击 Shift 回到 [`Self::Off`]。
    Locked,
}

impl ShiftState {
    /// 当前是否处于大写态。
    pub const fn is_upper(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// 按下一次 Shift 键，按距上次按下的间隔更新状态。
    pub fn tap(&mut self, now_ms: u64, last_tap_ms: &mut Option<u64>) {
        let within_double =
            last_tap_ms.is_some_and(|prev| now_ms.saturating_sub(prev) <= DOUBLE_TAP_MS);
        *self = match *self {
            Self::Off => {
                *last_tap_ms = Some(now_ms);
                Self::Once
            }
            Self::Once if within_double => {
                *last_tap_ms = None;
                Self::Locked
            }
            Self::Once | Self::Locked => {
                *last_tap_ms = None;
                Self::Off
            }
        };
    }

    /// 消费一次字母输入：单次大写退回小写，锁定态保持不变。
    pub fn consume_letter(&mut self) {
        if *self == Self::Once {
            *self = Self::Off;
        }
    }
}
