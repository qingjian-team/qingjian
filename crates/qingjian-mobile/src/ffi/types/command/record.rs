//! C ABI 命令：键盘要宿主执行的一件事（上屏、删字、挪光标等），按 [`QjCommandKind`] 读对应字段。

use crate::ffi::types::command::kind::QjCommandKind;

/// 宿主从命令队列取出的一条命令。
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct QjCommand {
    /// 命令类型。
    pub kind: QjCommandKind,

    /// 仅 `DeleteBackward` 有效。
    pub delete_count: u32,

    /// 仅 `MoveCursor` 有效（负向左，正向右）。
    pub cursor_delta: i32,

    /// 仅 `EditAction` 有效：`0..=5` 方向移动（上/下/左/右/首/尾），`6` 全选、`7` 复制、`8` 剪切、`9` 粘贴。
    pub edit_op: u8,

    /// 仅 `EditAction` 移动类有效：非 0 表示带着选区移动。
    pub edit_selecting: u8,

    /// 仅 `CommitText` 有效：指向 UTF-8 字节缓冲（非 NUL 结尾，有效期至下次 `qj_mobile_next_command` 或销毁句柄）。
    pub text_ptr: *const u8,

    /// 仅 `CommitText` 有效：UTF-8 字节长度。
    pub text_len: usize,
}

impl Default for QjCommand {
    fn default() -> Self {
        Self {
            kind: QjCommandKind::None,
            delete_count: 0,
            cursor_delta: 0,
            edit_op: 0,
            edit_selecting: 0,
            text_ptr: std::ptr::null(),
            text_len: 0,
        }
    }
}
