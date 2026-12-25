//! 对 IMK 客户端对象（实现 `IMKTextInput` 协议的代理）的薄封装。
//!
//! objc2-input-method-kit 没有为 IMKTextInput 生成绑定，这里用 `msg_send!` 直接发消息。

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};
use objc2_app_kit::{
    NSColor, NSUnderlineColorAttributeName, NSUnderlineStyleAttributeName, NSWindowLevel,
};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSNotFound, NSNumber, NSRange, NSRect, NSString,
};
use qingjian_core::SurroundingText;

/// `{NSNotFound, 0}`：不替换任何已有文本，插到当前位置。
const NO_REPLACEMENT: NSRange = NSRange::new(NSNotFound as usize, 0);

thread_local! {
    /// 上次 [`take_inserted`] 以来交给应用的字数，组句结束的日志用（见 `host::CompositionTrace`）。
    static INSERTED: Cell<usize> = const { Cell::new(0) };
}

/// 取走并清零上屏字数。
pub fn take_inserted() -> usize {
    INSERTED.with(|inserted| inserted.replace(0))
}

#[derive(Clone, Copy)]
pub struct TextClient<'a> {
    /// IMK 传进来的 `sender`。
    object: &'a AnyObject,
}

impl<'a> TextClient<'a> {
    pub fn new(object: &'a AnyObject) -> Self {
        Self { object }
    }

    /// 设置 marked text（未上屏文本），光标放在第 `cursor` 个字符处。空串等于清除。
    pub fn set_marked_text(&self, text: &str, cursor: usize) {
        let string = NSString::from_str(text);
        let cursor = NSRange::new(cursor.min(text.chars().count()), 0);
        unsafe {
            let style = NSNumber::new_i32(0);
            // 显式提供预编辑样式；宿主仍可能绘制自己的组句下划线。
            let color = NSColor::colorWithDeviceRed_green_blue_alpha(0.0, 0.0, 0.0, 0.0);
            let attributes = NSDictionary::from_slices(
                &[NSUnderlineStyleAttributeName, NSUnderlineColorAttributeName],
                &[&*style as &AnyObject, &*color],
            );
            let marked = NSAttributedString::new_with_attributes(&string, &attributes);
            let _: () = msg_send![
                self.object,
                setMarkedText: &*marked,
                selectionRange: cursor,
                replacementRange: NO_REPLACEMENT
            ];
        }
    }

    /// 上屏。
    pub fn insert_text(&self, text: &str) {
        INSERTED.with(|inserted| inserted.set(inserted.get() + text.chars().count()));
        let string = NSString::from_str(text);
        unsafe {
            let _: () =
                msg_send![self.object, insertText: &*string, replacementRange: NO_REPLACEMENT];
        }
    }

    /// 应用里当前选中的文字与它的范围（翻译用）。没有选区、应用不支持读文本、超过 `max_chars` 个字符都返回 `None`。
    pub fn selected_text(&self, max_chars: usize) -> Option<(String, NSRange)> {
        let selected: NSRange = unsafe { msg_send![self.object, selectedRange] };
        if selected.location == NSNotFound as usize
            || selected.length == 0
            || selected.length > max_chars
        {
            return None;
        }
        let text: Option<Retained<NSAttributedString>> =
            unsafe { msg_send![self.object, attributedSubstringFromRange: selected] };
        let text = text?.string().to_string();
        (!text.trim().is_empty()).then_some((text, selected))
    }

    /// 用 `text` 替换应用里 `range` 那段文字（翻译结果替换选区）。
    pub fn replace_range(&self, text: &str, range: NSRange) {
        let string = NSString::from_str(text);
        unsafe {
            let _: () = msg_send![self.object, insertText: &*string, replacementRange: range];
        }
    }

    /// 读光标附近的文本给联想与本地模型当上下文：marked text 之前 `before` 个字符、之后 `after` 个字符。
    ///
    /// 不少非原生 AppKit 应用（Chrome / Electron / Zed / Qt / Firefox）只实现 `NSTextInputClient`
    /// 而不实现 `IMKTextInput` 的 `-length`（会返回 `0` 或 `-1`），但 `selectedRange` 与
    /// `attributedSubstringFromRange:` 仍可用；因此仅当 `length` 为正且不小于光标位置时才用它截断，
    /// 不再因为 `length == 0` 直接放弃。若 `length <= 0` 且光标也在 0（无法区分空框与终端占位桩 `{0, 0}`）
    /// 且不读后文时仍返回 `None`，由 Core 安全退回本地历史。不知道长度又要读后文时，后文读不到或读出空串
    /// 也返回 `None`：成对符号的退格与跳过要分清「读不到」与「读到空」。
    pub fn surrounding_text(&self, before: usize, after: usize) -> Option<SurroundingText> {
        let (raw_len, selected, marked): (isize, NSRange, NSRange) = unsafe {
            (
                msg_send![self.object, length],
                msg_send![self.object, selectedRange],
                msg_send![self.object, markedRange],
            )
        };
        let (before_range, after_range, has_known_len) =
            surrounding_ranges(raw_len, selected, marked, before, after)?;
        let read = |range: NSRange| -> Option<String> {
            if range.length == 0 {
                return Some(String::new());
            }
            let text: Option<Retained<NSAttributedString>> =
                unsafe { msg_send![self.object, attributedSubstringFromRange: range] };
            text.map(|t| t.string().to_string())
        };
        let before_text = read(before_range)?;
        let after_text = after_text_or_unknown(has_known_len, after, read(after_range))?;
        tracing::debug!(
            raw_len,
            selected_loc = selected.location,
            marked_loc = marked.location,
            marked_len = marked.length,
            before_chars = before_text.chars().count(),
            after_chars = after_text.chars().count(),
            "surrounding_text read"
        );
        Some(SurroundingText {
            before: before_text,
            after: after_text,
        })
    }

    /// 正在输入的应用的 bundle identifier（`com.apple.Terminal`），按应用改行为用；应用没给返回 `None`。
    pub fn bundle_identifier(&self) -> Option<String> {
        let bundle: Option<Retained<NSString>> =
            unsafe { msg_send![self.object, bundleIdentifier] };
        bundle.map(|b| b.to_string()).filter(|b| !b.is_empty())
    }

    /// 光标（marked text 起点）所在行在屏幕坐标系里的矩形，用来定位候选窗口。
    /// 应用不支持时返回零矩形，窗口就会落在屏幕左下角，至少看得见。
    pub fn caret_rect(&self) -> NSRect {
        let mut rect = NSRect::ZERO;
        unsafe {
            let _: Option<Retained<NSDictionary>> = msg_send![self.object, attributesForCharacterIndex: 0usize, lineHeightRectangle: &mut rect];
        }
        rect
    }

    /// 当前输入客户端所在窗口的层级（`IMKTextInput.windowLevel`，协议返回 `CGWindowLevel` / `i32`）。
    /// 截图工具、悬浮词典等应用会把输入浮窗放在 `kCGPopUpMenuWindowLevel`（101）之上，候选窗据此动态抬升。
    pub fn window_level(&self) -> Option<NSWindowLevel> {
        let responds: bool =
            unsafe { msg_send![self.object, respondsToSelector: sel!(windowLevel)] };
        if !responds {
            return None;
        }
        let level: i32 = unsafe { msg_send![self.object, windowLevel] };
        Some(level as NSWindowLevel)
    }
}

/// 根据 IMK 返回的 `length` / `selectedRange` / `markedRange` 推算前文与后文的 `NSRange`。
/// 返回 `(before_range, after_range, has_known_len)`；无法可靠定位时返回 `None`。
fn surrounding_ranges(
    raw_len: isize,
    selected: NSRange,
    marked: NSRange,
    before: usize,
    after: usize,
) -> Option<(NSRange, NSRange, bool)> {
    let not_found = NSNotFound as usize;
    if selected.location == not_found {
        return None;
    }
    // 组句中光标在 marked text 里；上下文以 marked text 为界。长度为 0 是没有在组句：
    // 拼音删空之后 TextEdit 仍报上一段的起点，照它截会漏掉之后打的字
    let (mut start, mut end) = if marked.location == not_found || marked.length == 0 {
        (
            selected.location,
            selected.location.saturating_add(selected.length),
        )
    } else {
        (
            marked.location,
            marked.location.saturating_add(marked.length),
        )
    };
    // 比光标位置还短的 `length` 不可信（有的应用只报当前段落），当作不知道长度
    let known_len = (raw_len > 0)
        .then_some(raw_len as usize)
        .filter(|&len| len != not_found && len >= end);
    if let Some(len) = known_len {
        start = start.min(len);
        end = end.min(len);
        let before_start = start.saturating_sub(before);
        let before_range = NSRange::new(before_start, start - before_start);
        let after_range = NSRange::new(end, after.min(len.saturating_sub(end)));
        return Some((before_range, after_range, true));
    }
    // `length <= 0`（Chrome / Electron / Zed / Qt 等未实现 IMK `length`）：
    // 若 `start == 0` 且不读后文，无法区分「真在框首」和「不支持的占位桩 `{0, 0}`」，退回本地历史。
    if start == 0 && after == 0 {
        return None;
    }
    let before_start = start.saturating_sub(before);
    let before_range = NSRange::new(before_start, start - before_start);
    let after_range = NSRange::new(end, after);
    Some((before_range, after_range, false))
}

/// 光标后文：长度已知时照读；不知道长度又要读后文时，读不到或读出空串都算「读不到」（`None`），
/// 让成对符号的退格与跳过走它们自己的兜底；不读后文时是空串。
fn after_text_or_unknown(
    has_known_len: bool,
    after: usize,
    read: Option<String>,
) -> Option<String> {
    if has_known_len {
        read
    } else if after == 0 {
        Some(String::new())
    } else {
        read.filter(|text| !text.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::{after_text_or_unknown, surrounding_ranges};
    use objc2_foundation::{NSNotFound, NSRange};

    #[test]
    fn native_app_with_length_clamps_before_and_after() {
        let nf = NSNotFound as usize;
        let (b, a, known) =
            surrounding_ranges(20, NSRange::new(10, 0), NSRange::new(nf, 0), 128, 5)
                .expect("native range");
        assert!(known);
        assert_eq!(b, NSRange::new(0, 10));
        assert_eq!(a, NSRange::new(10, 5));
    }

    #[test]
    fn non_appkit_app_with_zero_or_negative_length_still_reads_before_cursor() {
        let nf = NSNotFound as usize;
        for raw_len in [0isize, -1isize] {
            let (b, a, known) =
                surrounding_ranges(raw_len, NSRange::new(10, 0), NSRange::new(nf, 0), 128, 0)
                    .expect("chrome/zed/electron range");
            assert!(!known);
            assert_eq!(b, NSRange::new(0, 10));
            assert_eq!(a, NSRange::new(10, 0));
        }
    }

    #[test]
    fn zero_length_at_origin_without_after_falls_back_to_history() {
        let nf = NSNotFound as usize;
        assert!(surrounding_ranges(0, NSRange::new(0, 0), NSRange::new(nf, 0), 128, 0).is_none());
        assert!(surrounding_ranges(0, NSRange::new(nf, 0), NSRange::new(nf, 0), 128, 0).is_none());
    }

    #[test]
    fn composing_uses_marked_range_boundary_even_when_length_is_zero() {
        let (b, a, known) = surrounding_ranges(0, NSRange::new(15, 0), NSRange::new(10, 5), 64, 0)
            .expect("marked range");
        assert!(!known);
        assert_eq!(b, NSRange::new(0, 10));
        assert_eq!(a, NSRange::new(15, 0));
    }

    #[test]
    fn an_empty_marked_range_is_not_a_boundary() {
        // 光标在第 2 位，应用还报着上一段拼音的起点（第 1 位、长度 0）：前文要读到光标
        let (b, _, known) = surrounding_ranges(2, NSRange::new(2, 0), NSRange::new(1, 0), 64, 0)
            .expect("cursor range");
        assert!(known);
        assert_eq!(b, NSRange::new(0, 2));
        // 光标挪到了那个起点前面，同样以光标为准
        let (b, _, _) = surrounding_ranges(3, NSRange::new(1, 0), NSRange::new(3, 0), 64, 0)
            .expect("cursor range");
        assert_eq!(b, NSRange::new(0, 1));
    }

    #[test]
    fn length_shorter_than_the_cursor_is_treated_as_unknown() {
        let nf = NSNotFound as usize;
        let (b, a, known) =
            surrounding_ranges(5, NSRange::new(100, 0), NSRange::new(nf, 0), 128, 5)
                .expect("cursor beyond reported length");
        assert!(!known);
        assert_eq!(b, NSRange::new(0, 100));
        assert_eq!(a, NSRange::new(100, 5));
    }

    #[test]
    fn unreadable_after_text_without_known_length_is_unknown() {
        // 成对符号的退格与跳过要分清「读不到」与「读到空」：读不到时走它们自己的兜底
        assert_eq!(after_text_or_unknown(false, 2, None), None);
        assert_eq!(after_text_or_unknown(false, 2, Some(String::new())), None);
        assert_eq!(
            after_text_or_unknown(false, 2, Some("）".to_owned())),
            Some("）".to_owned())
        );
        assert_eq!(after_text_or_unknown(false, 0, None), Some(String::new()));
        assert_eq!(
            after_text_or_unknown(true, 2, Some(String::new())),
            Some(String::new())
        );
        assert_eq!(after_text_or_unknown(true, 2, None), None);
    }
}
