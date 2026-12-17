//! C FFI 持有的不透明键盘句柄：包裹 [`MobileKeyboard`] 与复用命令缓冲。

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use super::cloud_bridge::{BridgeGlossState, BridgePredictorState};
use crate::keyboard::MobileKeyboard;
use crate::session::ShellCommand;

pub struct QjMobileHandle {
    /// 移动端输入法实例。
    pub(crate) keyboard: MobileKeyboard,

    /// 等待薄壳逐条取走执行的命令队列。
    pub(crate) pending_commands: VecDeque<ShellCommand>,

    /// 最近一次出队的命令文本 UTF-8 缓冲，免去逐次 `CString` 堆分配与跨 FFI 释放。
    pub(crate) last_command_text: String,

    /// 最近一次查询类接口（preedit / a11y / 剪贴板图片槽位 / 常用语编辑预填 / 语音上屏 / 云桥接）的复用缓冲，
    /// 与 `last_command_text` 隔离，避免读状态时覆盖尚未消费的命令文本指针。
    pub(crate) last_query_text: String,

    /// 云联想桥接队列（仅启用云联想桥接时存在）。
    pub(crate) cloud_predictor: Option<Arc<Mutex<BridgePredictorState>>>,

    /// 云释义兜底桥接队列（仅启用云释义桥接时存在）。
    pub(crate) cloud_gloss: Option<Arc<Mutex<BridgeGlossState>>>,
}

impl QjMobileHandle {
    pub(crate) fn new(keyboard: MobileKeyboard) -> Self {
        Self {
            keyboard,
            pending_commands: VecDeque::new(),
            last_command_text: String::new(),
            last_query_text: String::new(),
            cloud_predictor: None,
            cloud_gloss: None,
        }
    }
}
