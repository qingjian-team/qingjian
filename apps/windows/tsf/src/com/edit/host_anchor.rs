//! 系统界面宿主（开始菜单、任务栏搜索）里的候选窗锚点。
//!
//! 开始菜单从屏幕底下滑上来，搜索框空着时 `GetTextExt` 一直给滑动前的坐标：落在宿主窗口外面，
//! 偏差随打开方式变，算不回来；框里有了字、重新排版之后才对。所以宿主窗口外的矩形一律不信，
//! 先按「搜索框贴着窗口顶部」估一个位置，量到真的再挪过去。

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::TextServices::{ITfContext, ITfContextView};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
use windows::core::BOOL;

use qingjian_platform::protocol::ScreenRect;

use super::anchor::selection_range;
use crate::com::candidates::immersive_host;

/// 编辑上下文所属的宿主窗口，只在它是系统界面宿主（[`immersive_host`]）时返回。
///
/// 进程内候选窗的 owner 也要它：owner 是宿主窗口，候选窗才能继承宿主那条 z-band。
pub(crate) fn immersive_window(context: &ITfContext) -> Option<u64> {
    let host = unsafe {
        context
            .GetActiveView()
            .and_then(|view: ITfContextView| view.GetWnd())
    }
    .map_or(0, |hwnd| hwnd.0 as u64);
    immersive_host(host).then_some(host)
}

/// `rect` 能不能当 `host` 里的光标位置：插入点要落在宿主窗口里；窗口位置问不到时放行。
pub(crate) fn inside_host(host: u64, rect: ScreenRect) -> bool {
    window_rect(host).is_none_or(|window| contains(window, rect))
}

/// 量不到可信光标时，在宿主窗口里估一个锚点；输入框的大小也问不到时为 `None`。
pub(crate) fn estimated_rect(context: &ITfContext, ec: u32, host: u64) -> Option<ScreenRect> {
    let window = window_rect(host)?;
    let view = unsafe { context.GetActiveView() }.ok()?;
    let field = unsafe { view.GetScreenExt() }.ok()?;
    let range = selection_range(context, ec)?;
    let mut text = RECT::default();
    unsafe { view.GetTextExt(ec, &range, &mut text, &mut BOOL(0)) }.ok()?;
    let rect = estimate(window, field, text)?;
    crate::com::log::log(&format!(
        "candidate anchor estimated in host rect=({},{},{},{})",
        rect.left, rect.top, rect.right, rect.bottom
    ));
    Some(rect)
}

fn window_rect(host: u64) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(HWND(host as _), &mut rect) }.ok()?;
    Some(rect)
}

fn contains(window: RECT, rect: ScreenRect) -> bool {
    let middle = rect.top + (rect.bottom - rect.top) / 2;
    (window.left..window.right).contains(&rect.left)
        && (window.top..window.bottom).contains(&middle)
}

/// 搜索框贴着窗口顶部，上面留的空不到一个框高：从窗口顶边往下两个框高正好让出它。
/// `field` 与 `text` 的坐标都是旧的，但两者的差（文字在框里的缩进）和框的高度是对的。
fn estimate(window: RECT, field: RECT, text: RECT) -> Option<ScreenRect> {
    let height = field.bottom - field.top;
    let indent = text.left - field.left;
    let left = window.left + indent;
    let bottom = window.top + height * 2;
    (height > 0 && indent >= 0 && left < window.right && bottom < window.bottom).then_some(
        ScreenRect {
            left,
            top: window.top,
            right: left,
            bottom,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    fn screen(rect: RECT) -> ScreenRect {
        ScreenRect {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }

    /// Windows 11 26H2、200% 缩放下的开始菜单窗口。
    const WINDOW: RECT = RECT {
        left: 640,
        top: 204,
        right: 2240,
        bottom: 1704,
    };

    #[test]
    fn stale_rects_fall_outside_the_host_window() {
        // 屏幕内、窗口下方；屏幕外
        assert!(!contains(WINDOW, screen(rect(818, 1774, 818, 1812))));
        assert!(!contains(WINDOW, screen(rect(730, 1894, 730, 1932))));
        assert!(contains(WINDOW, screen(rect(818, 274, 834, 312))));
    }

    /// 两种旧坐标偏得不一样，估出来是同一处：文字缩进对齐，搜索框（底边 326）露在外面。
    #[test]
    fn estimate_sits_right_below_the_search_box() {
        let expected = Some(screen(rect(728, 204, 728, 332)));
        for (field, text) in [
            (rect(642, 1882, 2062, 1946), rect(730, 1894, 730, 1932)),
            (rect(1282, 2086, 2702, 2150), rect(1370, 2098, 1370, 2136)),
        ] {
            assert_eq!(estimate(WINDOW, field, text), expected);
        }
        // 框的大小问不出来，或者框有半个窗口高（不是搜索框）：不估
        assert_eq!(estimate(WINDOW, RECT::default(), RECT::default()), None);
        assert_eq!(
            estimate(WINDOW, rect(640, 204, 2240, 1704), rect(650, 210, 650, 240)),
            None
        );
    }
}
