//! 经 TSF 写文档文本的薄封装，避开 Rust 空切片的悬垂指针（`0x2`）。
//!
//! `windows-rs` 的 `ITfInsertAtSelection::InsertTextAtSelection` 与 `ITfRange::SetText` 把 `&[u16]` 的指针和长度
//! 原样传给 COM。空切片的指针是 `NonNull::<u16>::dangling()`（`0x2`，非 NULL），有的宿主只判非 NULL、
//! 不看长度就去读第一个字，会当场访问越界（#367、#998、#1409）。
//!
//! 空文本传指向静态 `0u16`（`L""`）的指针配 `cch = 0`，不论宿主判空还是读首字都安全；
//! 非空文本末尾补一个 `0u16`（不计入 `cch`），宿主按终止符读也不会越界。

use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::UI::TextServices::{
    INSERT_TEXT_AT_SELECTION_FLAGS, ITfInsertAtSelection, ITfRange,
};
use windows::core::{Error, Interface, PCWSTR, Result, Type};

/// 静态空宽串（`L""`），供 `cch == 0` 时作为合法可读指针传入 COM。
static EMPTY_WIDE: u16 = 0;

/// 为 COM 准备 UTF-16 缓冲：空串指向静态 `EMPTY_WIDE`，非空串末尾补 `0u16`。
struct WideText {
    owned: Vec<u16>,
    cch: i32,
}

impl WideText {
    fn new(text: &str) -> Result<Self> {
        if text.is_empty() {
            return Ok(Self {
                owned: Vec::new(),
                cch: 0,
            });
        }
        let mut owned: Vec<u16> = text.encode_utf16().collect();
        let cch = i32::try_from(owned.len()).map_err(|_| Error::from(E_INVALIDARG))?;
        owned.push(0);
        Ok(Self { owned, cch })
    }

    fn as_ptr(&self) -> *const u16 {
        if self.cch == 0 {
            &EMPTY_WIDE
        } else {
            self.owned.as_ptr()
        }
    }

    fn cch(&self) -> i32 {
        self.cch
    }
}

/// 替代 `ITfInsertAtSelection::InsertTextAtSelection`：空文本传合法 `L""` 指针配 `cch = 0`。
pub(super) fn insert_text_at_selection(
    insert: &ITfInsertAtSelection,
    ec: u32,
    flags: INSERT_TEXT_AT_SELECTION_FLAGS,
    text: &str,
) -> Result<ITfRange> {
    let wide = WideText::new(text)?;
    unsafe {
        let mut range = core::mem::zeroed();
        (Interface::vtable(insert).InsertTextAtSelection)(
            Interface::as_raw(insert),
            ec,
            flags,
            PCWSTR(wide.as_ptr()),
            wide.cch(),
            &mut range,
        )
        .and_then(|| Type::from_abi(range))
    }
}

/// 替代 `ITfRange::SetText`：空文本传合法 `L""` 指针配 `cch = 0`。
pub(super) fn set_range_text(range: &ITfRange, ec: u32, flags: u32, text: &str) -> Result<()> {
    let wide = WideText::new(text)?;
    unsafe {
        (Interface::vtable(range).SetText)(
            Interface::as_raw(range),
            ec,
            flags,
            PCWSTR(wide.as_ptr()),
            wide.cch(),
        )
        .ok()
    }
}

#[cfg(test)]
mod tests {
    use core::ptr::NonNull;

    use super::WideText;

    #[test]
    fn empty_wide_text_points_to_readable_nul_not_dangling() {
        let wide = WideText::new("").unwrap();
        let ptr = wide.as_ptr();
        assert_eq!(wide.cch(), 0);
        assert!(!ptr.is_null());
        assert_ne!(ptr, NonNull::<u16>::dangling().as_ptr());
        assert_eq!(unsafe { *ptr }, 0);
    }

    #[test]
    fn non_empty_wide_text_is_nul_terminated_with_exact_cch() {
        let wide = WideText::new("你好").unwrap();
        assert_eq!(wide.cch(), 2);
        let slice = unsafe { core::slice::from_raw_parts(wide.as_ptr(), 3) };
        assert_eq!(slice, &[0x4F60, 0x597D, 0]);
    }
}
