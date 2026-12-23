//! 触摸与定时、取命令、拼音行、补全、撤销条、验证码识别与高度调节。

use std::ffi::c_char;

use bamboo_slip::TouchEvent;

use crate::session::{EditAction, ShellCommand};

use crate::ffi::c_str_opt;
use crate::ffi::guard::ffi_guard;
use crate::ffi::handle::QjMobileHandle;
use crate::ffi::types::{QjCommand, QjCommandKind, QjTouchPhase, QjTouchResult};

use crate::ffi::api::enqueue_outcome;

/// 投递一条多点触控事件（像素坐标，左上角原点）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_touch(
    handle: *mut QjMobileHandle,
    pointer_id: u64,
    phase: u8,
    x_px: f32,
    y_px: f32,
    time_ms: u64,
) -> QjTouchResult {
    ffi_guard("qj_mobile_touch", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return QjTouchResult::default();
        };
        let Some(phase) = QjTouchPhase::from_raw(phase) else {
            return QjTouchResult::default();
        };
        let outcome = handle.keyboard.on_touch(TouchEvent {
            id: pointer_id,
            phase: phase.into(),
            x: x_px,
            y: y_px,
            time_ms,
        });
        enqueue_outcome(handle, outcome)
    })
}

/// 定时驱动（退格长按连删等）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_tick(handle: *mut QjMobileHandle, now_ms: u64) -> QjTouchResult {
    ffi_guard("qj_mobile_tick", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return QjTouchResult::default();
        };
        let outcome = handle.keyboard.on_tick(now_ms);
        enqueue_outcome(handle, outcome)
    })
}

/// 从待执行命令队列取出下一条命令；队列空时返回 `QjCommandKind::None`。
///
/// # Safety
/// `handle` 必须有效。返回的 `text_ptr` 仅在下一次调用本函数或销毁句柄前有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_next_command(handle: *mut QjMobileHandle) -> QjCommand {
    ffi_guard("qj_mobile_next_command", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return QjCommand::default();
        };
        let Some(command) = handle.pending_commands.pop_front() else {
            return QjCommand::default();
        };
        match command {
            ShellCommand::CommitText(text) => {
                handle.last_command_text = text;
                QjCommand {
                    kind: QjCommandKind::CommitText,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::DeleteBackward(count) => QjCommand {
                kind: QjCommandKind::DeleteBackward,
                delete_count: count,
                ..QjCommand::default()
            },
            ShellCommand::MoveCursor(delta) => QjCommand {
                kind: QjCommandKind::MoveCursor,
                cursor_delta: delta,
                ..QjCommand::default()
            },
            ShellCommand::Edit(action) => {
                let (edit_op, edit_selecting) = match action {
                    EditAction::Move {
                        direction,
                        selecting,
                    } => (direction.as_raw(), u8::from(selecting)),
                    EditAction::SelectAll => (6, 0),
                    EditAction::Copy => (7, 0),
                    EditAction::Cut => (8, 0),
                    EditAction::Paste => (9, 0),
                };
                QjCommand {
                    kind: QjCommandKind::EditAction,
                    edit_op,
                    edit_selecting,
                    ..QjCommand::default()
                }
            }
            ShellCommand::ClearBeforeCursor => QjCommand {
                kind: QjCommandKind::ClearBeforeCursor,
                ..QjCommand::default()
            },
            ShellCommand::InsertNewline => QjCommand {
                kind: QjCommandKind::InsertNewline,
                ..QjCommand::default()
            },
            ShellCommand::AdvanceInputMode => QjCommand {
                kind: QjCommandKind::AdvanceInputMode,
                ..QjCommand::default()
            },
            ShellCommand::HideKeyboard => QjCommand {
                kind: QjCommandKind::HideKeyboard,
                ..QjCommand::default()
            },
            ShellCommand::OpenSettings => QjCommand {
                kind: QjCommandKind::OpenSettings,
                ..QjCommand::default()
            },
            ShellCommand::OpenVoice => QjCommand {
                kind: QjCommandKind::OpenVoice,
                ..QjCommand::default()
            },
            ShellCommand::OpenTranslate => QjCommand {
                kind: QjCommandKind::OpenTranslate,
                ..QjCommand::default()
            },
            ShellCommand::OpenClipboard { phrases_first } => QjCommand {
                kind: QjCommandKind::OpenClipboard,
                edit_selecting: u8::from(phrases_first),
                ..QjCommand::default()
            },
            ShellCommand::SetSetting { key, value } => {
                handle.last_command_text = format!("{key}={value}");
                QjCommand {
                    kind: QjCommandKind::SetSetting,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::SetHeightPercent { percent, commit } => QjCommand {
                kind: QjCommandKind::SetHeightPercent,
                delete_count: u32::from(percent),
                edit_selecting: u8::from(commit),
                ..QjCommand::default()
            },
            ShellCommand::CopyToClipboard(text) => {
                handle.last_command_text = text;
                QjCommand {
                    kind: QjCommandKind::CopyToClipboard,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::ClipboardChanged => QjCommand {
                kind: QjCommandKind::ClipboardChanged,
                ..QjCommand::default()
            },
            ShellCommand::VoiceHoldStart => QjCommand {
                kind: QjCommandKind::VoiceHoldStart,
                ..QjCommand::default()
            },
            ShellCommand::VoiceCancel => QjCommand {
                kind: QjCommandKind::VoiceCancel,
                ..QjCommand::default()
            },
            ShellCommand::VoiceFinish { act, hide } => QjCommand {
                kind: QjCommandKind::VoiceFinish,
                edit_op: u8::from(act),
                edit_selecting: u8::from(hide),
                ..QjCommand::default()
            },
            ShellCommand::CommitImage(path) => {
                handle.last_command_text = path;
                QjCommand {
                    kind: QjCommandKind::CommitImage,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::SaveImage(path) => {
                handle.last_command_text = path;
                QjCommand {
                    kind: QjCommandKind::SaveImage,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::CommitPair { text, back } => {
                handle.last_command_text = text;
                QjCommand {
                    kind: QjCommandKind::CommitPair,
                    delete_count: back,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::SkipCloser(closer) => {
                handle.last_command_text = closer;
                QjCommand {
                    kind: QjCommandKind::SkipCloser,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::DeletePair { open, close } => {
                handle.last_command_text = format!("{open}{close}");
                QjCommand {
                    kind: QjCommandKind::DeletePair,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::ShowNotice(text) => {
                handle.last_command_text = text;
                QjCommand {
                    kind: QjCommandKind::ShowNotice,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::PrepareBackspace => QjCommand {
                kind: QjCommandKind::PrepareBackspace,
                ..QjCommand::default()
            },
            ShellCommand::ToggleGameKeyboard => QjCommand {
                kind: QjCommandKind::ToggleGameKeyboard,
                ..QjCommand::default()
            },
            ShellCommand::DeleteLine => QjCommand {
                kind: QjCommandKind::DeleteLine,
                ..QjCommand::default()
            },
            ShellCommand::DeleteWord => QjCommand {
                kind: QjCommandKind::DeleteWord,
                ..QjCommand::default()
            },
            ShellCommand::DeleteDragStep(steps) => QjCommand {
                kind: QjCommandKind::DeleteDragStep,
                delete_count: steps,
                ..QjCommand::default()
            },
            ShellCommand::EndDeleteDrag => QjCommand {
                kind: QjCommandKind::EndDeleteDrag,
                ..QjCommand::default()
            },
            ShellCommand::TopBarHeightChanged(height_pt) => QjCommand {
                kind: QjCommandKind::TopBarHeightChanged,
                delete_count: height_pt,
                ..QjCommand::default()
            },
            ShellCommand::TranslateRequest {
                seq,
                text,
                source,
                target,
            } => {
                handle.last_command_text = format!("{seq}\t{source}\t{target}\t{text}");
                QjCommand {
                    kind: QjCommandKind::TranslateRequest,
                    delete_count: seq as u32,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::TranslateCancel => QjCommand {
                kind: QjCommandKind::TranslateCancel,
                ..QjCommand::default()
            },
            ShellCommand::NoticeAction(action_id) => {
                handle.last_command_text = action_id;
                QjCommand {
                    kind: QjCommandKind::NoticeAction,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
            ShellCommand::OtpConsumed(code) => {
                handle.last_command_text = code;
                QjCommand {
                    kind: QjCommandKind::OtpConsumed,
                    text_ptr: handle.last_command_text.as_ptr(),
                    text_len: handle.last_command_text.len(),
                    ..QjCommand::default()
                }
            }
        }
    })
}

/// 读取当前组句的拼音/假名/拆词实时预览串（空串表示不在组句，`*out_len = 0`）。
///
/// # Safety
/// `handle` 必须有效；`out_len` 若非空必须可写。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_preedit(
    handle: *mut QjMobileHandle,
    out_len: *mut usize,
) -> *const u8 {
    ffi_guard("qj_mobile_preedit", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            if !out_len.is_null() {
                unsafe { *out_len = 0 };
            }
            return std::ptr::null();
        };
        handle.last_query_text.clear();
        handle.last_query_text.push_str(handle.keyboard.preedit());
        if !out_len.is_null() {
            unsafe { *out_len = handle.last_query_text.len() };
        }
        if handle.last_query_text.is_empty() {
            std::ptr::null()
        } else {
            handle.last_query_text.as_ptr()
        }
    })
}

/// 非组句态按光标前文字刷新邮箱后缀或算式结果补全；候选有变化返回非 0。
///
/// # Safety
/// `handle` 必须有效；`before_cursor` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_complete(
    handle: *mut QjMobileHandle,
    before_cursor: *const c_char,
) -> u8 {
    ffi_guard("qj_mobile_complete", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let Some(before) = (unsafe { c_str_opt(before_cursor) }) else {
            return 0;
        };
        u8::from(handle.keyboard.complete(before))
    })
}

/// 删除键上滑清空光标前文字后，在候选条放一个「撤销」按钮。
///
/// # Safety
/// `handle` 必须有效；`text` 若非空必须为合法 UTF-8 C 字符串。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_offer_undo_clear(
    handle: *mut QjMobileHandle,
    text: *const c_char,
) {
    ffi_guard("qj_mobile_offer_undo_clear", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return;
        };
        let Some(text) = (unsafe { c_str_opt(text) }) else {
            return;
        };
        if !text.is_empty() {
            handle.keyboard.offer_undo_clear(text);
        }
    })
}

/// 识别文本中的短期验证码（与桌面/Android 共用 `qingjian_core::otp::detect`）。
/// 命中返回 1，并把纯数字验证码以 NUL 结尾写入 `out_code`、`contextual`（1 表示带短信上下文）写入 `out_contextual`；未命中返回 0。
///
/// # Safety
/// `text` 须为合法 UTF-8 C 字符串；`out_code` 须指向至少 `out_code_cap` 字节的可写缓冲；`out_contextual` 可为空。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_detect_otp(
    text: *const c_char,
    out_code: *mut c_char,
    out_code_cap: usize,
    out_contextual: *mut u8,
) -> u8 {
    ffi_guard("qj_mobile_detect_otp", || {
        let Some(input) = (unsafe { c_str_opt(text) }) else {
            return 0;
        };
        if out_code.is_null() || out_code_cap < 2 {
            return 0;
        }
        let Some(found) = qingjian_core::otp::detect(input) else {
            return 0;
        };
        let bytes = found.code.as_bytes();
        let copy_len = bytes.len().min(out_code_cap - 1);
        // SAFETY: 调用方保证 `out_code` 可写 `out_code_cap` 字节；只写 `copy_len + 1 <= out_code_cap` 字节，`out_contextual` 已判空。
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), out_code.cast::<u8>(), copy_len);
            *out_code.add(copy_len) = 0;
            if !out_contextual.is_null() {
                *out_contextual = u8::from(found.contextual);
            }
        }
        1
    })
}

/// 查询当前是否处于键盘高度调节模式（非 0 表示是）。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_is_resizing(handle: *const QjMobileHandle) -> u8 {
    ffi_guard("qj_mobile_is_resizing", || {
        let Some(handle) = (unsafe { handle.as_ref() }) else {
            return 0;
        };
        u8::from(handle.keyboard.is_resizing())
    })
}

/// 处理高度调节手柄上下拖动（`delta_px` 为相对按下点向上移动的像素数，`done != 0` 表示抬手提交）。
/// 返回新入队的待消费命令数。
///
/// # Safety
/// `handle` 必须有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_mobile_on_resize_drag(
    handle: *mut QjMobileHandle,
    delta_px: f32,
    done: u8,
) -> u32 {
    ffi_guard("qj_mobile_on_resize_drag", || {
        let Some(handle) = (unsafe { handle.as_mut() }) else {
            return 0;
        };
        let commands = handle.keyboard.on_resize_drag(delta_px, done != 0);
        let count = commands.len() as u32;
        handle.pending_commands.extend(commands);
        count
    })
}
