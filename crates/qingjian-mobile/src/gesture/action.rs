//! 手势状态机产出的高层语义动作。

use qingjian_core::{SwipePoint, TouchHint};

use crate::layout::KeyAction;
use crate::session::EditAction;

/// 非组句时全键盘 `z / x / c / v` 下滑对应的编辑快捷动作（#948）。
pub(crate) fn letter_down_edit_action(ch: char) -> Option<EditAction> {
    match ch.to_ascii_lowercase() {
        'z' => Some(EditAction::SelectAll),
        'x' => Some(EditAction::Cut),
        'c' => Some(EditAction::Copy),
        'v' => Some(EditAction::Paste),
        _ => None,
    }
}

/// `z / x / c / v` 下滑编辑动作的气泡文案。
pub(crate) fn letter_down_edit_label(action: EditAction) -> &'static str {
    match action {
        EditAction::SelectAll => "全选",
        EditAction::Cut => "剪切",
        EditAction::Copy => "复制",
        EditAction::Paste => "粘贴",
        _ => "",
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum GestureAction {
    /// 触发一个按键（`flicked` 为真表示上滑输出角标，`repeat` 为真表示退格长按连发）。
    Key {
        /// 按键语义动作。
        action: KeyAction,

        /// 是否触发了上滑角标。
        flicked: bool,

        /// 是否为长按自动重复（仅退格使用）。
        repeat: bool,

        /// 落点靠近邻键时的提示，点在中间为 `None`。
        touch_hint: Option<TouchHint>,
    },

    /// 点击了候选条第 `index` 个候选词。
    SelectCandidate(usize),

    /// 点击了左侧栏第 `index` 条（拼音筛选或标点）。
    TapSide(usize),

    /// 切换 Shift 大小写。
    ShiftChanged,

    /// 空格横滑逐字移动光标（负向左，正向右）。
    MoveCursor(i32),

    /// 删除键上滑清空（组句中清空组句，非组句清空光标前文字）。
    ClearBefore,

    /// 删除键下滑删除光标前的整行（组句中补回按下删掉的字母后落定再删整行）。
    DeleteLine,

    /// 删除键快速左划删除光标前的一个词（或组句内退一步）。
    DeleteWord,

    /// 非组句时 `z / x / c / v` 下滑触发的全选 / 剪切 / 复制 / 粘贴（#948）。
    EditAction(EditAction),

    /// 删除键横向左拖开始（进入逐格删词 / 右滑放回模式）。
    BeginDeleteDrag,

    /// 删除键横向拖动滑过 `steps` 格（正数往左删，负数往右放回）。
    MoveDeletePointer(i32),

    /// 删除键横向拖动结束（松手结算净删除并挂「撤销」）。
    EndDeleteDrag,

    /// 完成一笔滑行轨迹，交 Core `SwipeDecoder` 解码。
    Swipe(Vec<SwipePoint>),

    /// 按住某个键帽达到长按阈值（350ms），弹出长按选择气泡。
    LongPressKey {
        /// 发起长按的手指 id。
        pointer_id: u64,

        /// 键帽槽位 id。
        key_id: usize,

        /// 按下时的 x 像素坐标。
        down_x: f32,

        /// 按下时的 y 像素坐标。
        down_y: f32,
    },

    /// 按住候选条中某个候选词达到长按阈值（350ms），弹出译词 / 删除选择气泡。
    LongPressCandidate {
        /// 发起长按的手指 id。
        pointer_id: u64,

        /// 候选下标。
        candidate_index: usize,

        /// 按下时的 x 像素坐标。
        down_x: f32,
    },

    /// 按住空格键不动达到语音阈值（400ms），请求启动按住说话。
    SpaceHold {
        /// 按住空格的手指 id。
        pointer_id: u64,
    },

    /// 候选条水平滑动松手后的惯性速度（px/s，正值表示 scroll_px 增大）。
    CandidateFling {
        /// 初始惯性速度（px/s）。
        velocity_px_s: f32,

        /// 松手时间戳（ms）。
        time_ms: u64,
    },
}
