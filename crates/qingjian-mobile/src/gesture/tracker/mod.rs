//! 多点触控手势跟踪器：把原始 [`TouchEvent`] 翻译成高层 [`GestureAction`]，并维护按压键、滑行轨迹与候选滚动。

mod down;
mod slide;
mod tick;
mod up;

use std::collections::{HashMap, HashSet};

use qingjian_core::SwipePoint;

use crate::layout::KeyAction;

use crate::gesture::config::GestureConfig;
use crate::gesture::pointer::{FlickDir, PointerTarget};
use crate::gesture::shift::ShiftState;

/// 离开按下点超过该距离才开始判定上滑方向（逻辑点，与安卓 `TRACK_SLOP_DP` 同值）。
const TRACK_SLOP_PT: f32 = 10.0;

/// 上滑触发角标或删键清空的最小垂直位移（逻辑点，与安卓 `FLICK_DP` 同值）。
const FLICK_UP_PT: f32 = 18.0;

/// 上滑扇形斜率上限（约偏离竖直 50°，与安卓 `FLICK_SLOPE` 同值）。
const FLICK_SLOPE: f32 = 1.2;

/// 九宫格数字键键高较大（54pt），快打拇指从下排移向上排时极易带出 18pt 轻微上移，
/// 误触数字上滑会直接把未打完的中文强行顶上屏并插入数字（如 `XML8`）；提高阈值并收窄角度防误触。
const NINE_KEY_FLICK_UP_PT: f32 = 30.0;

const NINE_KEY_FLICK_SLOPE: f32 = 0.85;

/// 空格横滑每移动一格光标的水平步长（逻辑点，与安卓 `CURSOR_STEP_DP` 同值）。
const CURSOR_STEP_PT: f32 = 14.0;

/// 删除键左拖每删一格词 / 右滑放回一格的水平步长（逻辑点，与安卓 `DELETE_STEP_DP` 同值）。
const DELETE_STEP_PT: f32 = 14.0;

/// 滑行输入触发阈值：相对按下字母键宽度的倍数（与安卓 `SwipeTrail.START_KEYS` 同值）。
const SWIPE_START_KEYS: f32 = 0.6;

/// 候选条从点击转为水平滚动的最小水平位移（逻辑点）。
const STRIP_DRAG_PT: f32 = 6.0;

/// 退格长按启动连删前的首次等待时间（毫秒）。
const REPEAT_INITIAL_MS: u64 = 400;

/// 退格长按连删的重复间隔（毫秒）。
const REPEAT_INTERVAL_MS: u64 = 50;

/// 键帽 / 候选长按弹出选择气泡的等待时间（毫秒，与安卓 `LONG_PRESS_MS` 同值）。
const LONG_PRESS_MS: u64 = 350;

/// 按住空格不动进入语音说话的等待时间（毫秒，与安卓 `VOICE_HOLD_MS` 同值）。
const VOICE_HOLD_MS: u64 = 400;

fn has_long_press_choices(action: &KeyAction) -> bool {
    matches!(
        action,
        KeyAction::Letter { flick: Some(_), .. }
            | KeyAction::NineKeyDigit(_)
            | KeyAction::StrokeKey { .. }
            | KeyAction::PairKey { .. }
            | KeyAction::ToggleLanguage
    )
}

fn is_rollover_committable(action: &KeyAction) -> bool {
    matches!(
        action,
        KeyAction::Letter { .. }
            | KeyAction::NineKeyDigit(_)
            | KeyAction::StrokeKey { .. }
            | KeyAction::PairKey { .. }
            | KeyAction::Separator
            | KeyAction::ZhuyinKey(_)
            | KeyAction::SemicolonShift
            | KeyAction::Text(_)
            | KeyAction::Punct { .. }
            | KeyAction::Space
    )
}

#[derive(Debug, Default)]
pub struct GestureTracker {
    /// 手势开关配置。
    config: GestureConfig,

    /// 当前活跃手指表（按 `pointer_id` 索引）。
    pointers: HashMap<u64, PointerTarget>,

    /// 当前 Shift 大小写状态。
    shift: ShiftState,

    /// 上次单击 Shift 的时间戳（毫秒）。
    last_shift_ms: Option<u64>,

    /// 候选条当前水平滚动偏移（像素，>= 0）。
    candidate_scroll_px: f32,

    /// 候选条最大可滚动偏移（像素）。
    max_candidate_scroll_px: f32,

    /// 退格长按连删状态：`Some((pointer_id, next_fire_ms))`。
    backspace_repeat: Option<(u64, u64)>,

    /// 待触发长按选择气泡的定时状态：`Some((pointer_id, fire_at_ms))`。
    pending_long_press: Option<(u64, u64)>,

    /// 待触发长按空格说话的定时状态：`Some((pointer_id, fire_at_ms))`。
    pending_space_hold: Option<(u64, u64)>,

    /// 上一次按下的候选下标（用于按下高亮反馈）。
    highlighted_candidate: Option<usize>,

    /// 正在追踪滑行轨迹的手指 id。
    swipe_pointer: Option<u64>,

    /// 本笔滑行触发距离阈值（像素）。
    swipe_threshold_px: f32,

    /// 本笔是否已进入滑行态（进入后显示轨迹线并取消单键点按）。
    swipe_active: bool,

    /// 当前采集到的滑行轨迹采样点（像素坐标）。
    swipe_points: Vec<SwipePoint>,
}

impl GestureTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// 读取当前手势配置。
    pub fn config(&self) -> GestureConfig {
        self.config
    }

    /// 更新手势开关配置。
    pub fn set_config(&mut self, config: GestureConfig) {
        self.config = config;
        if !config.swipe_input {
            self.clear_swipe();
        }
    }

    /// 当前活跃滑行轨迹点（未进入滑行态时为空切片）。
    pub fn swipe_trail(&self) -> &[SwipePoint] {
        if self.swipe_active {
            &self.swipe_points
        } else {
            &[]
        }
    }

    /// 当前 Shift 状态。
    pub fn shift(&self) -> ShiftState {
        self.shift
    }

    /// 重置 Shift（例如切换输入框或键盘模式时）。
    pub fn reset_shift(&mut self) {
        self.shift = ShiftState::Off;
        self.last_shift_ms = None;
    }

    /// 消费一次字母输入后的 Shift 状态回退。
    pub fn consume_letter_shift(&mut self) {
        self.shift.consume_letter();
    }

    /// 当前所有处于按下状态的键帽 id 集合（滑行激活中的手指不再高亮单键）。
    pub fn pressed_keys(&self) -> HashSet<usize> {
        self.pointers
            .iter()
            .filter_map(|(id, target)| {
                if self.swipe_active && self.swipe_pointer == Some(*id) {
                    return None;
                }
                match *target {
                    PointerTarget::Key {
                        key_id,
                        cursor_mode: false,
                        ..
                    } => Some(key_id),
                    _ => None,
                }
            })
            .collect()
    }

    /// 当前需要显示弹起气泡的键帽列表 `(key_id, flick_dir)`。
    pub fn active_popups(&self) -> Vec<(usize, FlickDir)> {
        self.pointers
            .iter()
            .filter_map(|(id, target)| {
                if self.swipe_active && self.swipe_pointer == Some(*id) {
                    return None;
                }
                match *target {
                    PointerTarget::Key {
                        key_id,
                        flick_dir,
                        cursor_mode: false,
                        delete_drag: false,
                        ..
                    } => Some((key_id, flick_dir)),
                    _ => None,
                }
            })
            .collect()
    }

    /// 当前被按住高亮的候选下标。
    pub fn highlighted_candidate(&self) -> Option<usize> {
        self.highlighted_candidate
    }

    /// 是否有手指正按在候选条上（用于阻止晚到云联想在手指下方插队挪位，issue #1330）。
    pub fn has_strip_pointer(&self) -> bool {
        self.pointers
            .values()
            .any(|target| matches!(target, PointerTarget::Strip { .. }))
    }

    /// 当前候选条水平滚动偏移（像素）。
    pub fn candidate_scroll_px(&self) -> f32 {
        self.candidate_scroll_px
    }

    /// 候选内容变化时重置候选条滚动位置。
    pub fn reset_candidate_scroll(&mut self) {
        self.candidate_scroll_px = 0.0;
        self.highlighted_candidate = None;
    }

    /// 按增量步进候选条水平滚动（供惯性滑动使用）；偏移发生有效变化返回 true。
    pub fn scroll_candidate_by(&mut self, delta_px: f32) -> bool {
        let next = (self.candidate_scroll_px + delta_px).clamp(0.0, self.max_candidate_scroll_px);
        let changed = (next - self.candidate_scroll_px).abs() >= 0.25;
        self.candidate_scroll_px = next;
        changed
    }

    /// 更新候选条最大可滚动范围并钳制当前偏移。
    pub fn set_max_candidate_scroll(&mut self, max_scroll_px: f32) {
        self.max_candidate_scroll_px = max_scroll_px.max(0.0);
        self.candidate_scroll_px = self
            .candidate_scroll_px
            .clamp(0.0, self.max_candidate_scroll_px);
    }

    /// 清理所有活跃手指与滑行轨迹（例如切换布局或重置会话时）。
    pub fn cancel_all(&mut self) {
        self.pointers.clear();
        self.backspace_repeat = None;
        self.pending_long_press = None;
        self.pending_space_hold = None;
        self.highlighted_candidate = None;
        self.clear_swipe();
    }

    /// 取消单根手指的后续点按与定时触发（用于长按选择气泡接管抬手后避免重复触发原键）。
    pub fn cancel_pointer(&mut self, pointer_id: u64) {
        let _ = self.on_cancel(pointer_id);
    }

    /// 让当前按着空格的手指直接进入横滑移光标模式（用于关闭「长按空格说话」时的长按空格）。
    pub fn enter_cursor_mode(&mut self, pointer_id: u64) -> bool {
        if let Some(PointerTarget::Key { cursor_mode, .. }) = self.pointers.get_mut(&pointer_id)
            && !*cursor_mode
        {
            *cursor_mode = true;
            return true;
        }
        false
    }
}
