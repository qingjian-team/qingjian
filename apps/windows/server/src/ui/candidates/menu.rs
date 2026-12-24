//! 候选右键菜单的窗口：候选窗上面一块不抢焦点的分层窗口，菜单由青简渲染器画成位图贴上去（与 macOS 同一份画法）。
//! 左上角贴着鼠标，下面 / 右边放不下就往上 / 往左翻；鼠标移动换悬停项重画，点中一项就关窗、经点击回调交回 Router。
//! 菜单可见期间临时挂低级鼠标钩子，点在卡片内容区外即异步收起而不吞原点击；敲键、候选窗重画或收起时也关掉。
//! 窗口与状态都在 UI 线程上（只有一个菜单）。

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, GetCursorPos, HC_ACTION, HHOOK, HTCLIENT,
    HTTRANSPARENT, IDC_ARROW, LoadCursorW, MA_NOACTIVATE, MSLLHOOKSTRUCT, PostMessageW, SW_HIDE,
    SW_SHOWNA, SetWindowsHookExW, ShowWindow, UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_RBUTTONDOWN,
    WM_XBUTTONDOWN, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};
use windows::core::{PCWSTR, Result, w};

use qingjian_platform::candidate_menu::MenuCard;
use qingjian_render::{FontLibrary, HitTarget, MenuStyle, Rendered, Renderer, Theme};

use super::click::{self, CandidateMouse};
use crate::dispatch::CandidateMenu;
use crate::ui::window_class::WindowClass;
use crate::ui::{layered, monitor};

const CLASS_NAME: PCWSTR = w!("QingjianCandidateMenu");

/// `TrackMouseEvent` 登记后鼠标离开窗口时来的消息（定义在 `Win32_UI_Controls`，为一个常量不开那个特性）。
const WM_MOUSELEAVE: u32 = 0x02A3;

/// 低级鼠标钩子发现菜单外按下时投递给菜单窗口的关闭消息。
/// 不能用 `WM_APP`：那已是 UI 线程消息循环的 `WM_WAKE`，在 `DispatchMessageW` 前就会被截走。
const WM_DISMISS_OUTSIDE: u32 = WM_APP + 1;

static CLASS: WindowClass = WindowClass::new();

/// 菜单弹着没有，给工人线程看（窗口与其余状态只在 UI 线程上）。
static OPEN: AtomicBool = AtomicBool::new(false);

struct Menu {
    hwnd: HWND,

    /// 菜单用自己的渲染器：与候选窗共用会打断候选窗的过渡动画。第一次弹时才建；建不成为 `Some(None)`。
    renderer: Option<Option<Renderer>>,

    /// 弹着的那份；`None` 是收着。
    open: Option<CandidateMenu>,

    /// 弹出时从候选窗手里接过来的当前主题（候选窗的渲染器早就解析好了）。
    /// 菜单不去读主题目录：用户主题多、带图时那是一次 UI 线程上的整轮扫盘与解析。
    theme: Option<Theme>,

    hovered: Option<usize>,

    dark: bool,

    /// 这次弹出时算好的菜单样式。主题在菜单开着的时候不会变，弹出时算一次就够 ——
    /// 鼠标每划过一项都要重画，不能每次都去读主题目录（那是 UI 线程上的整轮扫盘 + 解析）。
    style: MenuStyle,

    dpi: u32,

    /// 卡片的屏幕矩形（物理像素）。
    card: MenuCard,

    /// 位图左上角的屏幕坐标。
    position: (i32, i32),

    rendered: Option<Rendered>,

    /// 菜单弹着时挂的 `WH_MOUSE_LL`。
    hook: Option<HHOOK>,
}

thread_local! {
    static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) };
}

/// 建窗口（隐藏）。候选窗建好时调。
pub(super) fn install() -> Result<()> {
    CLASS.ensure(|| WNDCLASSEXW {
        lpfnWndProc: Some(wndproc),
        hInstance: super::super::module_handle(),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
        lpszClassName: CLASS_NAME,
        ..Default::default()
    })?;
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            CLASS_NAME,
            w!("青简候选菜单"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(super::super::module_handle()),
            None,
        )?
    };
    MENU.with(|menu| {
        *menu.borrow_mut() = Some(Menu {
            hwnd,
            renderer: None,
            open: None,
            theme: None,
            hovered: None,
            dark: false,
            style: MenuStyle::system(false),
            dpi: 96,
            card: MenuCard {
                left: 0.0,
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
            },
            position: (0, 0),
            rendered: None,
            hook: None,
        });
    });
    Ok(())
}

/// 在 `menu.point` 弹出菜单；`theme` 是候选窗渲染器那份已解析的主题（系统绘制时为 `None`）。
pub(super) fn open(menu: CandidateMenu, dark: bool, dpi: u32, theme: Option<Theme>) {
    close();
    let point = POINT {
        x: menu.point.0,
        y: menu.point.1,
    };
    let shown = MENU.with(|cell| {
        let mut cell = cell.borrow_mut();
        let state = cell.as_mut()?;
        state.open = Some(menu);
        state.theme = theme;
        state.hovered = None;
        state.dark = dark;
        state.dpi = dpi;
        state.refresh_style();
        let rendered = state.render()?;
        let work = monitor::work_area_near(point);
        let card = MenuCard::place(
            (point.x.into(), point.y.into()),
            (
                rendered.content_width.into(),
                rendered.content_height.into(),
            ),
            MenuCard {
                left: work.left.into(),
                top: work.top.into(),
                right: work.right.into(),
                bottom: work.bottom.into(),
            },
        );
        state.position = (
            card.left as i32 - rendered.content_x as i32,
            card.top as i32 - rendered.content_y as i32,
        );
        state.card = card;
        Some(state.hwnd)
    });
    // 显示放在借用之外：ShowWindow 会同步发 WM_NCHITTEST 之类回到窗口过程
    if let Some(hwnd) = shown
        && present()
    {
        let _ = unsafe { ShowWindow(hwnd, SW_SHOWNA) };
        OPEN.store(true, Ordering::Relaxed);
        watch_outside_clicks();
    } else {
        close();
    }
}

/// 挂上低级鼠标钩子：菜单不抢焦点，收不到别的窗口上的点击。挂不上时菜单照常用，只是点外面不收起。
fn watch_outside_clicks() {
    let hook = unsafe {
        SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(mouse_proc),
            Some(super::super::module_handle()),
            0,
        )
    };
    match hook {
        Ok(hook) => MENU.with(|cell| {
            if let Some(state) = cell.borrow_mut().as_mut() {
                state.hook = Some(hook);
            }
        }),
        Err(error) => tracing::warn!(%error, "candidate menu mouse hook install failed"),
    }
}

/// 读出菜单弹着没有并记成收起；哪个线程都能调，窗口由随后的 [`close`] 收。
pub(in crate::ui) fn take_open() -> bool {
    OPEN.swap(false, Ordering::Relaxed)
}

/// 收起菜单；没弹着就什么都不做。
pub(super) fn close() {
    let closed = MENU.with(|cell| {
        let mut cell = cell.borrow_mut();
        let state = cell.as_mut()?;
        state.open.take()?;
        state.hovered = None;
        Some((state.hwnd, state.hook.take()))
    });
    let Some((hwnd, hook)) = closed else {
        return;
    };
    OPEN.store(false, Ordering::Relaxed);
    if let Some(hook) = hook
        && let Err(error) = unsafe { UnhookWindowsHookEx(hook) }
    {
        tracing::warn!(%error, "candidate menu mouse hook removal failed");
    }
    let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
}

impl Menu {
    /// 按当前悬停项画一遍，留着结果给命中与贴图用。
    fn render(&mut self) -> Option<&Rendered> {
        let titles: Vec<&str> = self.open.as_ref()?.items.iter().map(|(_, t)| *t).collect();
        let style = self.style;
        let renderer = self
            .renderer
            .get_or_insert_with(|| match FontLibrary::system("zh-CN") {
                Ok(library) => Some(Renderer::new(library)),
                Err(error) => {
                    tracing::warn!(%error, "candidate menu font library failed to load");
                    None
                }
            })
            .as_mut()?;
        renderer.set_locale(qingjian_platform::glyph_locale::ui_glyph_locale());
        let scale = self.dpi.max(96) as f32 / 96.0;
        match renderer.render_menu(&titles, self.hovered, &style, scale) {
            Ok(rendered) => self.rendered = Some(rendered),
            Err(error) => {
                tracing::warn!(%error, "candidate menu render failed");
                return None;
            }
        }
        self.rendered.as_ref()
    }

    /// 弹出时算一次菜单样式并存下来：用候选窗渲染器手里那份已解析的主题，读不进来就用控件的浅色 / 深色默认。
    ///
    /// 只在这里算样式 —— [`Self::render`] 每次划过高亮项都要调，那里必须便宜；主题目录一次也不碰。
    fn refresh_style(&mut self) {
        if self.open.is_none() {
            self.style = MenuStyle::system(self.dark);
            return;
        }
        // 主题对象是从一份浅色的解析结果克隆过来的（候选窗按外观现取深浅），
        // 这里按当前深浅再取一次，否则深色下菜单会是白底
        self.style = match self.theme.as_ref() {
            Some(theme) => theme.with_dark(self.dark).menu_style(self.dark),
            None => MenuStyle::system(self.dark),
        };
    }

    /// 屏幕上这一点在不在菜单卡片上（投影不算）。
    fn covers(&self, pt: POINT) -> bool {
        self.open.is_some() && self.card.contains(pt.x.into(), pt.y.into())
    }

    /// 屏幕上这一点落在第几项上。
    fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        let rendered = self.rendered.as_ref()?;
        let x = (x - self.position.0 - rendered.content_x as i32) as f32;
        let y = (y - self.position.1 - rendered.content_y as i32) as f32;
        rendered
            .hits
            .iter()
            .find(|region| region.contains(x, y))
            .and_then(|region| match region.target {
                HitTarget::MenuItem(item) => Some(item),
                HitTarget::Candidate(_)
                | HitTarget::Translation { .. }
                | HitTarget::Page(_)
                | HitTarget::Panel(_) => None,
            })
    }
}

/// 把最近画的位图贴上去，返回贴没贴成。
fn present() -> bool {
    MENU.with(|cell| {
        let cell = cell.borrow();
        let Some(state) = cell.as_ref() else {
            return false;
        };
        let Some(rendered) = &state.rendered else {
            return false;
        };
        layered::present(state.hwnd, &rendered.pixmap, state.position).is_ok()
    })
}

fn cursor() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    Some((point.x, point.y))
}

/// 光标在第几项上；状态正被借着（窗口过程被同步调进来）时当没有。
fn item_under_cursor() -> Option<usize> {
    let (x, y) = cursor()?;
    MENU.with(|cell| cell.try_borrow().ok()?.as_ref()?.item_at(x, y))
}

/// 悬停项变了就重画。
fn hover(hwnd: HWND, item: Option<usize>) {
    let changed = MENU.with(|cell| {
        let Ok(mut cell) = cell.try_borrow_mut() else {
            return false;
        };
        let Some(state) = cell.as_mut() else {
            return false;
        };
        if state.open.is_none() || state.hovered == item {
            return false;
        }
        state.hovered = item;
        state.render().is_some()
    });
    if changed {
        present();
    }
    if item.is_some() {
        let mut track = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        let _ = unsafe { TrackMouseEvent(&mut track) };
    }
}

/// 点中一项：先关菜单，再把它的编号连同那一格交回 Router。
fn pick() {
    let Some(item) = item_under_cursor() else {
        return;
    };
    let picked = MENU.with(|cell| {
        let cell = cell.borrow();
        let menu = cell.as_ref()?.open.as_ref()?;
        Some((menu.offset, menu.items.get(item)?.0))
    });
    close();
    if let Some((offset, id)) = picked {
        click::send(CandidateMouse::MenuPick { offset, id });
    }
}

/// 鼠标键按下（滚轮、移动、抬起不算）。
fn is_button_down(msg: u32) -> bool {
    matches!(
        msg,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
    )
}

/// 菜单弹着时的低级鼠标钩子：在内容区外按下就投递收起消息，点击照常传给下面的窗口。
unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 && is_button_down(wparam.0 as u32) {
        // SAFETY: `HC_ACTION` 时 `lparam` 指向系统给的 `MSLLHOOKSTRUCT`，回调期间有效
        let pt = unsafe { (*(lparam.0 as *const MSLLHOOKSTRUCT)).pt };
        let outside = MENU.with(|cell| {
            let cell = cell.try_borrow().ok()?;
            let state = cell.as_ref()?;
            (state.open.is_some() && !state.covers(pt)).then_some(state.hwnd)
        });
        if let Some(hwnd) = outside {
            let _ = unsafe { PostMessageW(Some(hwnd), WM_DISMISS_OUTSIDE, WPARAM(0), LPARAM(0)) };
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        // 投影那圈穿透，只有卡片本身收鼠标
        WM_NCHITTEST => {
            let pt = POINT {
                x: (lparam.0 & 0xFFFF) as i16 as i32,
                y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
            };
            let inside = MENU.with(|cell| {
                cell.try_borrow()
                    .is_ok_and(|cell| cell.as_ref().is_some_and(|state| state.covers(pt)))
            });
            LRESULT(if inside {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            })
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            hover(hwnd, item_under_cursor());
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            hover(hwnd, None);
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            pick();
            LRESULT(0)
        }
        WM_DISMISS_OUTSIDE => {
            close();
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONUP, WM_MOUSEWHEEL, WM_RBUTTONUP};

    use super::*;

    #[test]
    fn only_button_downs_count() {
        assert!(is_button_down(WM_LBUTTONDOWN));
        assert!(is_button_down(WM_RBUTTONDOWN));
        assert!(is_button_down(WM_MBUTTONDOWN));
        assert!(is_button_down(WM_XBUTTONDOWN));
        assert!(!is_button_down(WM_MOUSEMOVE));
        assert!(!is_button_down(WM_LBUTTONUP));
        assert!(!is_button_down(WM_RBUTTONUP));
        assert!(!is_button_down(WM_MOUSEWHEEL));
    }
}
