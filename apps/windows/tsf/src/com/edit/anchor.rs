//! 候选窗口的定位锚点：组句起点 / 选区在屏幕上的物理像素矩形，拿不到时先试 Win32 光标
//! （`GetGUIThreadInfo`），仍拿不到再退到鼠标位置。
//! 组句期间拿不到时不再逐键追着鼠标走，由调用方沿用这一段先前的锚点（见 `composition::report_caret`）。
//!
//! 两种来源都会给出「量到但不是文字」的结果：AutoCAD 对折叠 / 空范围不看布局是否算完，直接回
//! 屏幕角的高 0 矩形（首键实测 `(2559,1399,2560,1399)`）；Firefox 在组句刚建立的那一拍返回
//! `TS_E_NOLAYOUT`。因此 `GetTextExt` 的结果要先过 [`has_layout`]，通过不了就交给调用方沿用
//! 本段先前的锚点并置补报标记，由轮询定时器隔一拍重测（#167）。
//!
//! Server 以 PerMonitorV2（物理像素）画候选窗，而本 DLL 跑在各宿主进程自己的 DPI 上下文里；
//! DPI-unaware / System-DPI-aware 宿主的 `GetTextExt` 与 `ClientToScreen` 返回的是虚拟化逻辑坐标，
//! 上报前统一经 `LogicalToPhysicalPointForPerMonitorDPI` 转为物理像素（PerMonitor 宿主原样直通）。
//!
//! 微信 4.x 对「非空范围」的 GetTextExt 只回终点处 1 像素残片（首键却给整行高，实测
//! (…,1062,…,1082) 对 (…,1063,…,1064)），锚点因此逐键跳、贴下方还盖住输入行——组句
//! 一律折叠到起点再量（对齐 weasel），残片按上次的正常行高补回整行。

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicI32, Ordering};

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, LogicalToPhysicalPointForPerMonitorDPI,
    SetThreadDpiAwarenessContext,
};
use windows::Win32::UI::TextServices::{
    ITfContext, ITfRange, TF_ANCHOR_START, TF_DEFAULT_SELECTION, TF_SELECTION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetCursorPos, GetGUIThreadInfo, GetWindowThreadProcessId,
};
use windows::core::BOOL;

use qingjian_platform::protocol::ScreenRect;

/// `range` 的屏幕矩形，拿不到（有些应用给全零 / 空矩形）先试 Win32 光标再退到鼠标处；残片矩形补回整行。
pub(crate) fn anchor_rect(context: &ITfContext, ec: u32, range: &ITfRange) -> ScreenRect {
    measured_rect(context, ec, range).unwrap_or_else(|| {
        crate::com::log::log("候选锚点 来源=鼠标回退");
        mouse_screen_rect()
    })
}

/// `range` 的屏幕矩形，拿不到（有些应用给全零 / 空矩形）为 `None`；残片矩形补回整行。
/// 每次量都留一行日志：候选框「上下乱跳」的排查全靠它（微信首键矩形坏掉一类的应用怪癖要有数据才能定）。
pub(crate) fn measured_rect(context: &ITfContext, ec: u32, range: &ITfRange) -> Option<ScreenRect> {
    // 先过形状判据，再补行高：AutoCAD 首键的 `(2559,1399,2560,1399)` 宽 1、高 0，绕过下面
    // `is_empty_rect` 的「宽高都不为正」；若先补行高，它会被补成 1 像素宽、一行高的竖条，
    // 之后无法与真光标区分（#167）。
    let (mut rect, source) = collapsed_rect(context, ec, range)
        .filter(|rect| has_layout(*rect))
        .map(|rect| (rect, "起点"))
        .or_else(|| {
            range_rect(context, ec, range)
                .filter(|rect| has_layout(*rect))
                .map(|rect| (rect, "整段"))
        })
        .or_else(|| gui_caret_rect(context).map(|rect| (rect, "光标")))?;
    let repaired = repair_degenerate(&mut rect);
    log_anchor(source, rect, repaired);
    Some(to_screen(rect))
}

/// 这个矩形是否像一行文字：高必须为正，且宽高不能都不足 2 像素。
///
/// `GetTextExt` 对「布局还没算完的范围」有两种坏返回值：高 0 的矩形（AutoCAD 首键给
/// `(2559,1399,2560,1399)`）和 1×1 的点，两者都不可能是光标所在的行。零宽、整行高的竖线光标
/// 与微信那种 1 像素高的残片都能通过，后者仍由 [`repair_degenerate`] 补回整行。
pub(crate) fn has_layout(rect: RECT) -> bool {
    rect.bottom > rect.top && (rect.right - rect.left > 1 || rect.bottom - rect.top > 1)
}

/// [`has_layout`] 的屏幕矩形版本，供调用方在选锚点前再筛一次（`gui_caret_rect` 不经过
/// `GetTextExt` 的形状判据）。
pub(crate) fn plausible(rect: ScreenRect) -> bool {
    has_layout(to_rect(rect))
}

/// 锚点来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnchorSource {
    /// 本拍量到且形状可信。
    Measured,
    /// 本段先前的锚点（含组句写前量到的段首种子）。
    Remembered,
    /// 最后兜底：鼠标处一个零宽、一行高的矩形。
    Mouse,
}

/// 候选锚点的取用顺序：本拍量到 → 本段先前 → 鼠标。纯函数形式便于单测覆盖顺序本身。
pub(crate) fn pick_anchor(
    measured: Option<ScreenRect>,
    remembered: Option<ScreenRect>,
    mouse: impl FnOnce() -> ScreenRect,
) -> (ScreenRect, AnchorSource) {
    match (measured, remembered) {
        (Some(rect), _) => (rect, AnchorSource::Measured),
        (None, Some(rect)) => (rect, AnchorSource::Remembered),
        (None, None) => (mouse(), AnchorSource::Mouse),
    }
}

/// 组句**起点**的矩形：克隆范围折叠到起点再量。组句期间起点不动，锚点逐键稳定；
/// 微信对空范围（光标点）的 GetTextExt 正常，正好绕开非空范围的残片实现（小狼毫
/// Composition.cpp 同款策略）。克隆再折叠，不动组句本体的范围。
fn collapsed_rect(context: &ITfContext, ec: u32, range: &ITfRange) -> Option<RECT> {
    let clone = unsafe { range.Clone() }.ok()?;
    unsafe { clone.Collapse(ec, TF_ANCHOR_START) }.ok()?;
    range_rect(context, ec, &clone)
}

/// 插入点（没有选区时是光标，有选区时是选区）的屏幕矩形，量不到为 `None`。「只在候选窗口」模式应用里不放 marked text，
/// 没有组句范围可量，就用它给候选窗口定位。
pub(crate) fn caret_rect(context: &ITfContext, ec: u32) -> Option<ScreenRect> {
    if let Some(range) = selection_range(context, ec)
        && let Some(rect) = measured_rect(context, ec, &range)
    {
        return Some(rect);
    }
    let mut rect = gui_caret_rect(context)?;
    let repaired = repair_degenerate(&mut rect);
    log_anchor("光标", rect, repaired);
    Some(to_screen(rect))
}

fn log_anchor(source: &str, rect: RECT, repaired: bool) {
    crate::com::log::log(&format!(
        "候选锚点 来源={source} rect=({},{},{},{}){}",
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        if repaired {
            "（残片已补整行）"
        } else {
            ""
        },
    ));
}

/// 当前选区的范围；`GetSelection` 移交所有权，由调用方释放。
pub(crate) fn selection_range(context: &ITfContext, ec: u32) -> Option<ITfRange> {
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
    unsafe { ManuallyDrop::take(&mut selection[0].range) }
}

/// 没有可量的范围时的锚点：鼠标处一个零宽、约一行高的矩形。
pub(crate) fn mouse_screen_rect() -> ScreenRect {
    to_screen(mouse_anchor())
}

/// 上一条正常锚点矩形量到的行高（物理像素），见 `repair_degenerate`。
static LAST_LINE_HEIGHT: AtomicI32 = AtomicI32::new(0);

/// 行高的可信区间：低于下限的是光标残片，高于上限的多半是整个编辑框，都不能当「一行」记。
const MIN_LINE_HEIGHT: i32 = 8;
const MAX_LINE_HEIGHT: i32 = 200;

/// `TS_E_NOLAYOUT`：应用声明这段文字的布局尚未算完。
const TS_E_NOLAYOUT: i32 = 0x8004_0206u32 as i32;

/// 残片矩形按「顶边＝行顶、行高＝上次的正常行高」补回整行：同一行内摆放不再翻转，
/// 残片底边也不会把窗口顶进输入行。返回是否补过。
fn repair_degenerate(rect: &mut RECT) -> bool {
    let height = rect.bottom - rect.top;
    if (MIN_LINE_HEIGHT..=MAX_LINE_HEIGHT).contains(&height) {
        LAST_LINE_HEIGHT.store(height, Ordering::Relaxed);
        return false;
    }
    let remembered = LAST_LINE_HEIGHT.load(Ordering::Relaxed);
    if height < MIN_LINE_HEIGHT && remembered >= MIN_LINE_HEIGHT {
        rect.bottom = rect.top + remembered;
        return true;
    }
    false
}

fn range_rect(context: &ITfContext, ec: u32, range: &ITfRange) -> Option<RECT> {
    let mut rect = RECT::default();
    let mut clipped = BOOL(0);
    let view = unsafe { context.GetActiveView() }.ok()?;
    match unsafe { view.GetTextExt(ec, range, &mut rect, &mut clipped) } {
        Ok(()) => {}
        // 布局未算完不等于应用不支持 GetTextExt：Firefox 在组句刚建立的那一拍对改动起点及其
        // 右侧的范围都返回它，几十毫秒后恢复。调用方会先沿用本段锚点，再由轮询定时器补量（#167）。
        Err(error) if error.code().0 == TS_E_NOLAYOUT => {
            crate::com::log::log("GetTextExt 返回 TS_E_NOLAYOUT，布局未算完");
            return None;
        }
        Err(error) => {
            crate::com::log::log(&format!("GetTextExt 失败: {error}"));
            return None;
        }
    }
    let hwnd = unsafe { view.GetWnd() }
        .ok()
        .filter(|hwnd| !hwnd.is_invalid());
    if is_empty_rect(&rect) {
        return None;
    }
    // 不实现真文本 store 的应用（部分全屏游戏）GetTextExt 会「成功」返回屏幕外假矩形
    // （Dota2 进程里实测拿到 (-1000,-1000,…)）。在宿主坐标空间先验是否在真实显示器上，
    // 筛掉后再换算到物理像素。
    if !rect_on_real_monitor(&rect) {
        crate::com::log::log(&format!(
            "GetTextExt 返回屏幕外矩形 ({},{},{},{})，忽略",
            rect.left, rect.top, rect.right, rect.bottom
        ));
        return None;
    }
    let hwnd = hwnd.or_else(|| gui_thread_info(context).and_then(focus_or_caret_hwnd));
    Some(to_physical(hwnd, rect))
}

/// 兜底：通过 `GetGUIThreadInfo` 取 Win32 标准光标（`rcCaret`），再映射到物理屏幕像素。
/// 覆盖 `GetTextExt` 失败或返回空矩形的老控件 / 编辑器（#167）。
fn gui_caret_rect(context: &ITfContext) -> Option<RECT> {
    let info = gui_thread_info(context)?;
    if info.hwndCaret.is_invalid() || is_empty_rect(&info.rcCaret) {
        return None;
    }
    let rect = map_rect_corners(info.rcCaret, |pt| unsafe {
        ClientToScreen(info.hwndCaret, pt).as_bool()
    })?;
    if !rect_on_real_monitor(&rect) {
        return None;
    }
    Some(to_physical(Some(info.hwndCaret), rect))
}

fn gui_thread_info(context: &ITfContext) -> Option<GUITHREADINFO> {
    let thread_id = host_thread_id(context);
    let mut info = GUITHREADINFO {
        cbSize: core::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetGUIThreadInfo(thread_id, &mut info).ok()? };
    Some(info)
}

fn host_thread_id(context: &ITfContext) -> u32 {
    let from_view = unsafe {
        context
            .GetActiveView()
            .ok()
            .and_then(|view| view.GetWnd().ok())
            .filter(|hwnd| !hwnd.is_invalid())
            .map(|hwnd| GetWindowThreadProcessId(hwnd, None))
            .filter(|&tid| tid != 0)
    };
    from_view.unwrap_or_else(|| unsafe { GetCurrentThreadId() })
}

fn focus_or_caret_hwnd(info: GUITHREADINFO) -> Option<HWND> {
    if !info.hwndCaret.is_invalid() {
        Some(info.hwndCaret)
    } else if !info.hwndFocus.is_invalid() {
        Some(info.hwndFocus)
    } else {
        None
    }
}

/// 将宿主窗口逻辑坐标空间里的矩形转成物理屏幕像素（PerMonitor 窗口下 API 原样返回）。
fn to_physical(hwnd: Option<HWND>, rect: RECT) -> RECT {
    let Some(hwnd) = hwnd.filter(|hwnd| !hwnd.is_invalid()) else {
        return rect;
    };
    map_rect_corners(rect, |pt| unsafe {
        LogicalToPhysicalPointForPerMonitorDPI(Some(hwnd), pt).as_bool()
    })
    .unwrap_or(rect)
}

fn is_empty_rect(rect: &RECT) -> bool {
    rect.right <= rect.left && rect.bottom <= rect.top
}

fn map_rect_corners(rect: RECT, mut map: impl FnMut(&mut POINT) -> bool) -> Option<RECT> {
    let mut top_left = POINT {
        x: rect.left,
        y: rect.top,
    };
    let mut bottom_right = POINT {
        x: rect.right,
        y: rect.bottom,
    };
    if !map(&mut top_left) || !map(&mut bottom_right) {
        return None;
    }
    Some(RECT {
        left: top_left.x,
        top: top_left.y,
        right: bottom_right.x,
        bottom: bottom_right.y,
    })
}

/// 矩形是否落在真实显示器上：以中心点命中哪块屏判定。多屏副屏负坐标是合法的，
/// 只有完全在所有显示器之外（如 (-1000,-1000) 这类假 store 返回值）才判无效。
fn rect_on_real_monitor(rect: &RECT) -> bool {
    let center = POINT {
        x: rect.left + (rect.right - rect.left) / 2,
        y: rect.top + (rect.bottom - rect.top) / 2,
    };
    unsafe { !MonitorFromPoint(center, MONITOR_DEFAULTTONULL).is_invalid() }
}

/// 物理屏幕像素下的鼠标位置：在 DPI-unaware 进程里临时切到 PerMonitorV2 读取再恢复，
/// 避免 `GetCursorPos` 返回虚拟化逻辑坐标。
fn mouse_anchor() -> RECT {
    let mut point = POINT::default();
    unsafe {
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = GetCursorPos(&mut point);
        // `SetThreadDpiAwarenessContext` 仅以 NULL 表示失败；`-1` 是合法的 `UNAWARE` 句柄，不能用 `is_invalid()`
        if !previous.0.is_null() {
            let _ = SetThreadDpiAwarenessContext(previous);
        }
    }
    RECT {
        left: point.x,
        top: point.y,
        right: point.x,
        bottom: point.y + 16,
    }
}

fn to_screen(rect: RECT) -> ScreenRect {
    ScreenRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn to_rect(rect: ScreenRect) -> RECT {
    RECT {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard};

    use super::*;

    /// 各测试都读写全局的 `LAST_LINE_HEIGHT`，并行跑会互相踩，拿这把锁排队。
    fn serial() -> MutexGuard<'static, ()> {
        static LOCK: Mutex<()> = Mutex::new(());
        LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn rect(top: i32, bottom: i32) -> RECT {
        RECT {
            left: 100,
            top,
            right: 103,
            bottom,
        }
    }

    // 微信输入框实测形状：首键整行高 20，之后每键 1 像素残片；补回后同一行底边一致，
    // 摆放判定不再翻转。
    #[test]
    fn fragment_is_repaired_to_last_line_height() {
        let _serial = serial();
        LAST_LINE_HEIGHT.store(0, Ordering::Relaxed);
        let mut orphan = rect(1063, 1064);
        assert!(!repair_degenerate(&mut orphan)); // 还没记过行高，照用残片
        assert_eq!(orphan.bottom, 1064);

        let mut first = rect(1062, 1082);
        assert!(!repair_degenerate(&mut first)); // 整行高，记下不补
        assert_eq!(first.bottom, 1082);

        let mut later = rect(1063, 1064);
        assert!(repair_degenerate(&mut later)); // 同行的残片补回整行
        assert_eq!(later.bottom, 1083);
    }

    // 整框矩形（整个编辑框那么高）不能当行高记，也不许被补。
    #[test]
    fn oversized_rect_is_neither_stored_nor_repaired() {
        let _serial = serial();
        LAST_LINE_HEIGHT.store(0, Ordering::Relaxed);
        let mut whole = rect(0, 900);
        assert!(!repair_degenerate(&mut whole));
        assert_eq!(whole.bottom, 900);
        assert_eq!(LAST_LINE_HEIGHT.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn zero_width_vertical_caret_is_not_empty() {
        let caret = RECT {
            left: 520,
            top: 330,
            right: 520,
            bottom: 355,
        };
        assert!(!is_empty_rect(&caret));
        assert!(is_empty_rect(&RECT::default()));
        assert!(is_empty_rect(&RECT {
            left: 10,
            top: 20,
            right: 10,
            bottom: 20,
        }));
    }

    #[test]
    fn map_rect_corners_transforms_both_corners_or_fails_cleanly() {
        let logical = RECT {
            left: 408,
            top: 277,
            right: 409,
            bottom: 302,
        };
        let scaled = map_rect_corners(logical, |pt| {
            pt.x *= 2;
            pt.y *= 2;
            true
        });
        assert_eq!(
            scaled,
            Some(RECT {
                left: 816,
                top: 554,
                right: 818,
                bottom: 604,
            })
        );
        let failed = map_rect_corners(logical, |_| false);
        assert_eq!(failed, None);
    }

    fn screen(left: i32, top: i32, width: i32, height: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    // AutoCAD 首键：屏幕右下角的 1×0 矩形（2560×1440 屏）。高 0 说明应用没有给出排版。
    #[test]
    fn corner_rect_without_height_is_not_a_caret() {
        assert!(!has_layout(RECT {
            left: 2559,
            top: 1399,
            right: 2560,
            bottom: 1399,
        }));
        assert!(!plausible(screen(2559, 1399, 1, 0)));
    }

    // 应用回的 1×1 点同样不是光标所在的行。
    #[test]
    fn one_pixel_point_is_not_a_caret() {
        assert!(!has_layout(RECT {
            left: 2559,
            top: 1399,
            right: 2560,
            bottom: 1400,
        }));
    }

    // 正常的一行字、零宽竖线光标、微信那种 1 像素高的残片都要放行：后者交给 `repair_degenerate`
    // 补回整行，误判会让候选窗退到鼠标位置。
    #[test]
    fn line_shaped_rects_pass() {
        assert!(plausible(screen(946, 821, 17, 17)));
        assert!(plausible(screen(50, 1359, 0, 19)));
        assert!(plausible(screen(100, 1063, 3, 1)));
    }

    #[test]
    fn anchor_prefers_measurement_then_memory_then_mouse() {
        let measured = screen(1, 2, 30, 20);
        let remembered = screen(5, 6, 17, 17);
        assert_eq!(
            pick_anchor(Some(measured), Some(remembered), || screen(9, 10, 0, 16)).1,
            AnchorSource::Measured
        );
        assert_eq!(
            pick_anchor(None, Some(remembered), || screen(9, 10, 0, 16)).1,
            AnchorSource::Remembered
        );
        assert_eq!(
            pick_anchor(None, None, || screen(9, 10, 0, 16)).1,
            AnchorSource::Mouse
        );
    }
}
