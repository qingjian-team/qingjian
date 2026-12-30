//! 成对符号（#928）的文档编辑：上屏后光标退回、跳过补上的右半边、以及空对退格双删。
//! 光标后是什么只在这里读得到：跳过与双删先核对，对不上就保持默认行为。
//! 全在异步读写会话里做（Chromium 系应用与系统代管的老控件不认这里改的选区，改发方向键 / Delete，见 `key::inject`）；
//! 括号、引号都是 BMP 字符，一个字就是一个 UTF-16 单元。

use std::mem::ManuallyDrop;

use windows::Win32::UI::TextServices::{
    ITfContext, ITfRange, TF_AE_END, TF_ANCHOR_END, TF_ANCHOR_START, TF_DEFAULT_SELECTION,
    TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::core::Result;

use super::text::set_range_text;

/// 探测光标后一个字符的结果：区分「确认到文档末尾」与「宿主不提供文本读取」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NextChar {
    Char(char),
    AtEnd,
    Unavailable,
}

/// 当前选区折成插入点（终点）；没有选区时为 `None`。
fn caret(context: &ITfContext, ec: u32) -> Option<ITfRange> {
    let mut selection = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    unsafe {
        context
            .GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)
            .ok()?;
    }
    if fetched == 0 {
        return None;
    }
    // GetSelection 移交 range 的所有权（ManuallyDrop），取出后由这里释放。
    let range = unsafe { ManuallyDrop::take(&mut selection[0].range) }?;
    unsafe { range.Collapse(ec, TF_ANCHOR_END) }.ok()?;
    Some(range)
}

/// 探测插入点前的一个字。
fn probe_prev_char(range: &ITfRange, ec: u32) -> Option<char> {
    let probe = unsafe { range.Clone() }.ok()?;
    let mut shifted = 0i32;
    unsafe { probe.ShiftStart(ec, -1, &mut shifted, std::ptr::null()) }.ok()?;
    if shifted != -1 {
        return None;
    }
    let mut buf = [0u16; 1];
    let mut fetched = 0u32;
    unsafe { probe.GetText(ec, 0, &mut buf, &mut fetched) }.ok()?;
    char::from_u32(u32::from(buf[0])).filter(|_| fetched == 1)
}

/// 探测插入点后的一个字。
fn probe_next_char(range: &ITfRange, ec: u32) -> NextChar {
    let Ok(probe) = (unsafe { range.Clone() }) else {
        return NextChar::Unavailable;
    };
    let mut shifted = 0i32;
    if unsafe { probe.ShiftEnd(ec, 1, &mut shifted, std::ptr::null()) }.is_err() {
        return NextChar::Unavailable;
    }
    if shifted != 1 {
        return NextChar::AtEnd;
    }
    let mut buf = [0u16; 1];
    let mut fetched = 0u32;
    if unsafe { probe.GetText(ec, 0, &mut buf, &mut fetched) }.is_err() {
        return NextChar::Unavailable;
    }
    if fetched != 1 {
        return NextChar::Unavailable;
    }
    char::from_u32(u32::from(buf[0])).map_or(NextChar::Unavailable, NextChar::Char)
}

/// 把插入点挪 `delta` 个字（负数往回）。
pub(super) fn move_caret(context: &ITfContext, ec: u32, delta: i32) -> Result<()> {
    let Some(range) = caret(context, ec) else {
        return Ok(());
    };
    let mut shifted = 0i32;
    unsafe {
        if delta < 0 {
            range.ShiftStart(ec, delta, &mut shifted, std::ptr::null())?;
            range.Collapse(ec, TF_ANCHOR_START)?;
        } else {
            range.ShiftEnd(ec, delta, &mut shifted, std::ptr::null())?;
            range.Collapse(ec, TF_ANCHOR_END)?;
        }
    }
    let selection = TF_SELECTION {
        range: ManuallyDrop::new(Some(range)),
        style: TF_SELECTIONSTYLE {
            ase: TF_AE_END,
            fInterimChar: false.into(),
        },
    };
    // SetSelection 不接管 range 的所有权，之后手动释放。
    let result = unsafe { context.SetSelection(ec, std::slice::from_ref(&selection)) };
    drop(ManuallyDrop::into_inner(selection.range));
    result
}

/// 删掉插入点后的 1 个 BMP 字符（用于原生 TSF 宿主的空对退格双删）。
pub(super) fn delete_next(context: &ITfContext, ec: u32) -> Result<()> {
    let Some(range) = caret(context, ec) else {
        return Ok(());
    };
    let mut shifted = 0i32;
    unsafe {
        range.ShiftEnd(ec, 1, &mut shifted, std::ptr::null())?;
    }
    if shifted == 1 {
        set_range_text(&range, ec, 0, "")?;
    }
    Ok(())
}

/// 原生 TSF 宿主由 `OnPreservedKey(GUID_PAIR_BACKSPACE)` 吃下退格后尝试原子双删：
/// - 仅当选区为空且光标前后正是 `(opener, closer)`（皆为 BMP 单单元）时，一次 `SetText` 同时删掉左右两半并返回 `true`；
/// - 其余情况（有非空选区、光标已被鼠标挪走、前后对不上）不动文档并返回 `false`，由上层回发原生 `VK_BACK` 交给宿主处理
///   （避免按单 UTF-16 单元截断 emoji 代理对、组合符号或 `\r\n`）。
pub(crate) fn try_delete_pair(
    context: &ITfContext,
    ec: u32,
    opener: char,
    closer: char,
) -> Result<bool> {
    let mut selection = [TF_SELECTION::default()];
    let mut fetched = 0u32;
    unsafe {
        context.GetSelection(ec, TF_DEFAULT_SELECTION, &mut selection, &mut fetched)?;
    }
    if fetched == 0 {
        return Ok(false);
    }
    let Some(range) = (unsafe { ManuallyDrop::take(&mut selection[0].range) }) else {
        return Ok(false);
    };
    let empty = unsafe { range.IsEmpty(ec) }.is_ok_and(|flag| flag.as_bool());
    if !empty {
        return Ok(false);
    }
    if probe_prev_char(&range, ec) != Some(opener)
        || probe_next_char(&range, ec) != NextChar::Char(closer)
    {
        return Ok(false);
    }
    let mut shifted_start = 0i32;
    let mut shifted_end = 0i32;
    unsafe {
        range.ShiftStart(ec, -1, &mut shifted_start, std::ptr::null())?;
        range.ShiftEnd(ec, 1, &mut shifted_end, std::ptr::null())?;
    }
    if shifted_start != -1 || shifted_end != 1 {
        return Ok(false);
    }
    set_range_text(&range, ec, 0, "")?;
    Ok(true)
}

/// 探测光标后面的一个字符。
pub(super) fn next_char_probe(context: &ITfContext, ec: u32) -> NextChar {
    let Some(range) = caret(context, ec) else {
        return NextChar::Unavailable;
    };
    probe_next_char(&range, ec)
}

/// 光标后面正是 `closer` 吗。
pub(super) fn next_is(context: &ITfContext, ec: u32, closer: char) -> bool {
    next_char_probe(context, ec) == NextChar::Char(closer)
}
