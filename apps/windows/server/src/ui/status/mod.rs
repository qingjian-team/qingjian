//! 悬浮状态条：桌面上常驻、可拖动的四格浮窗 `[中 / 英][，。/ ,.][符][⚙]`，「符」打开符号面板。缺省由青简渲染器画（[`super::painter`]），
//! `renderer = "system"` 时复用分层窗口合成器与候选窗口的 GDI 主题。
//!
//! 按下鼠标先 `DragDetect`：挪出拖动阈值就交给系统的移动循环（`WM_NCLBUTTONDOWN` + `HTCAPTION`），
//! 拖动中 `WM_MOVING` 把内容区挡在工作区里，结束时 `WM_EXITSIZEMOVE` 报新位置；没挪就是点击，按 x 落进哪格。`WM_MOUSEACTIVATE` 回 `MA_NOACTIVATE` 不抢焦点。
//! 右键（`WM_RBUTTONUP`）在鼠标处弹出与任务栏「中 / 英」图标同一份菜单，经 `StatusEvent::ShowMenu` 交 Router 汇总当前状态。
//! 一格的规格在 [`cell`]，摆放与点击在 [`placement`]。

mod cell;
mod foreground;
mod fullscreen;
mod placement;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;

use windows::Win32::Foundation::{
    COLORREF, E_INVALIDARG, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{GetDC, HDC, ReleaseDC, SetBkMode, TRANSPARENT};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{DragDetect, ReleaseCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, HTCAPTION, HTCLIENT, IDC_HAND,
    KillTimer, LoadCursorW, MA_NOACTIVATE, MSG, SendMessageW, SetTimer, WM_EXITSIZEMOVE,
    WM_LBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOVING, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{Error, PCWSTR, Result, w};

use qingjian_platform::Appearance;
use qingjian_render::StatusCell;

use self::cell::CellSpec;
use self::foreground::ForegroundHook;
use self::placement::{Placement, StatusAction};
use super::StatusEvents;
use super::candidates::resolve_dark;
use super::candidates::theme::Theme;
use super::candidates::view;
use super::layered::{self, Layered};
use super::monitor;
use super::painter::SharedPainter;
use super::window_class::WindowClass;
use crate::dispatch::StatusView;

const CLASS_NAME: PCWSTR = w!("QingjianStatusBar");
static CLASS: WindowClass = WindowClass::new();

/// 状态条与屏幕边缘的间隙（逻辑像素）。
const EDGE_GAP: i32 = 8;

thread_local! {
    /// 本线程活着的状态条：HWND → 摆放状态。窗口过程按 HWND 查，查不到（已析构）就忽略。
    static PLACEMENTS: RefCell<HashMap<isize, Rc<Placement>>> = RefCell::new(HashMap::new());
}

/// 悬浮状态条窗口。
pub(super) struct StatusBar {
    hwnd: HWND,

    /// 最近一次要显示的内容；还没显示过时为 `None`。
    data: RefCell<Option<StatusView>>,

    /// 按 DPI / 深浅造好的主题（复用候选窗口那套）。
    theme: RefCell<Rc<Theme>>,

    /// 上次用的 DPI，变了重建主题。
    dpi: Cell<u32>,

    /// 上次解析出的深浅，变了重建配色。
    dark: Cell<bool>,

    /// 摆放状态，与窗口过程共享。
    placement: Rc<Placement>,

    /// 前台窗口变化钩子（RAII）。
    _foreground_hook: ForegroundHook,

    /// 青简渲染器；`None` 走 GDI。
    painter: SharedPainter,
}

/// 各格从左到右的动作。
const ACTIONS: [StatusAction; 4] = [
    StatusAction::ToggleMode,
    StatusAction::TogglePunctuation,
    StatusAction::OpenSymbolPanel,
    StatusAction::OpenSettings,
];

/// 打开符号面板那一格的字。
const PANEL_TEXT: &str = "符";

/// 状态条循环动画的定时器 id（与全屏 1、前台 2 错开）。
const ANIMATION_TIMER: usize = 3;

impl StatusBar {
    /// 建一个隐藏的状态条窗口。
    pub(super) fn new(
        events: StatusEvents,
        painter: SharedPainter,
        ime_activity: Arc<AtomicU64>,
    ) -> Result<Self> {
        CLASS.ensure(|| WNDCLASSEXW {
            lpfnWndProc: Some(wndproc),
            hInstance: super::module_handle(),
            hCursor: unsafe { LoadCursorW(None, IDC_HAND) }.unwrap_or_default(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        })?;
        let dpi = unsafe { GetDpiForSystem() }.max(96);
        let dark = resolve_dark(Appearance::default());
        // NOACTIVATE：显示时不抢应用焦点。
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                CLASS_NAME,
                w!("青简状态条"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(super::module_handle()),
                None,
            )?
        };
        let placement = Rc::new(Placement::new(
            hwnd,
            layered::shadow_margin(dpi),
            events,
            ime_activity,
        ));
        PLACEMENTS.with(|map| map.borrow_mut().insert(hwnd.0 as isize, placement.clone()));
        let foreground_hook = ForegroundHook::install();
        Ok(Self {
            hwnd,
            data: RefCell::new(None),
            theme: RefCell::new(Rc::new(Theme::new(dpi, dark))),
            dpi: Cell::new(dpi),
            dark: Cell::new(dark),
            placement,
            _foreground_hook: foreground_hook,
            painter,
        })
    }

    /// 显示 / 更新：按记住的位置（首次用 `view.anchor`，都没有就右下角）摆放并重绘。
    pub(super) fn update(&self, view: StatusView) {
        if self.placement.pos.get().is_none() {
            self.placement.pos.set(view.anchor);
        }
        *self.data.borrow_mut() = Some(view);
        self.sync_theme();
        self.render();
    }

    pub(super) fn hide(&self) {
        self.placement.foreground.on_hide();
        fullscreen::hide(self.hwnd, &self.placement.fullscreen_hidden);
    }

    /// DPI 或深浅变了就重建主题。DPI 优先取所在位置显示器的，理由同候选窗口（#146）。
    fn sync_theme(&self) {
        let monitor_dpi = self
            .placement
            .pos
            .get()
            .and_then(|(x, y)| monitor::dpi_near(POINT { x, y }));
        let dpi = match (monitor_dpi, unsafe { GetDpiForWindow(self.hwnd) }) {
            (Some(dpi), _) => dpi,
            (None, 0) => self.dpi.get(),
            (None, dpi) => dpi,
        };
        let mode = self
            .data
            .borrow()
            .as_ref()
            .map(|view| view.appearance)
            .unwrap_or_default();
        let dark = resolve_dark(mode);
        if dpi != self.dpi.get() || dark != self.dark.get() {
            *self.theme.borrow_mut() = Rc::new(Theme::new(dpi, dark));
            self.dpi.set(dpi);
            self.dark.set(dark);
        }
    }

    /// 模式格的文字：中 / 英 / 越；中文开着双拼等方案时跟方案名，大千注音格子放不下「中 · 大千注音」，缩写成「注」。
    fn mode_text(view: &StatusView) -> String {
        match (view.mode.input.as_str(), &view.scheme) {
            ("中", _) if view.zhuyin => "注".to_owned(),
            ("中", Some(scheme)) => format!("中 · {scheme}"),
            (input, _) => input.to_owned(),
        }
    }

    /// 渲染器要的四格：模式（品牌色）、标点（生效时品牌色，否则灰）、符号面板（灰）、齿轮。
    fn status_cells(view: &StatusView) -> Vec<StatusCell> {
        vec![
            StatusCell::text(Self::mode_text(view), true),
            StatusCell::text(if view.full_width { "，。" } else { ",." }, view.full_width),
            StatusCell::text(PANEL_TEXT, false),
            StatusCell::Gear,
        ]
    }

    /// GDI 画法的各格，顺序同 [`ACTIONS`]。
    fn cells(&self, theme: &Theme) -> Vec<CellSpec> {
        let data = self.data.borrow();
        let Some(view) = data.as_ref() else {
            return Vec::new();
        };
        let punctuation_active = view.full_width;
        vec![
            CellSpec {
                text: Self::mode_text(view),
                font: theme.text_font,
                color: theme.cloud_color,
                action: StatusAction::ToggleMode,
            },
            CellSpec {
                text: if punctuation_active { "，。" } else { ",." }.to_owned(),
                font: theme.text_font,
                color: if punctuation_active {
                    theme.cloud_color
                } else {
                    theme.gloss_color
                },
                action: StatusAction::TogglePunctuation,
            },
            CellSpec {
                text: PANEL_TEXT.to_owned(),
                font: theme.text_font,
                color: theme.gloss_color,
                action: StatusAction::OpenSymbolPanel,
            },
            CellSpec {
                text: "\u{2699}".to_owned(),
                font: theme.symbol_font,
                color: theme.gloss_color,
                action: StatusAction::OpenSettings,
            },
        ]
    }

    /// 画好贴上并显示；顺带记下各格边界给点击用。渲染器画不成就走 GDI。
    fn render(&self) {
        let rendered = {
            let data = self.data.borrow();
            let mut painter = self.painter.borrow_mut();
            match (data.as_ref(), painter.as_mut()) {
                (Some(view), Some(painter)) => painter.render_status(
                    &Self::status_cells(view),
                    &view.mode,
                    self.dark.get(),
                    self.dpi.get(),
                    view.size,
                ),
                _ => None,
            }
        };
        let updated = match rendered {
            Some(rendered) => {
                let bitmap = &rendered.rendered;
                let content = (bitmap.content_width as i32, bitmap.content_height as i32);
                if content.0 <= 0 || content.1 <= 0 {
                    self.hide();
                    return;
                }
                let offset = (bitmap.content_x as i32, bitmap.content_y as i32);
                let size = (bitmap.pixmap.width() as i32, bitmap.pixmap.height() as i32);
                self.placement
                    .cells_start
                    .set(rendered.cell_start.round() as i32);
                *self.placement.cells.borrow_mut() = rendered
                    .cell_edges
                    .iter()
                    .zip(ACTIONS)
                    .map(|(edge, action)| (edge.round() as i32, action))
                    .collect();
                let anchor = self.anchor(offset, size, content);
                let result = layered::present(
                    self.hwnd,
                    &bitmap.pixmap,
                    (anchor.0 - offset.0, anchor.1 - offset.1),
                );
                self.schedule(rendered.rendered.next_frame);
                result
            }
            None => self.render_gdi(),
        };
        if updated.is_ok() {
            self.placement.foreground.on_show();
            fullscreen::show(self.hwnd, &self.placement.fullscreen_hidden);
        } else {
            self.hide();
        }
    }

    /// 内容左上角：记住的位置，没有就右下角，再夹进工作区；顺带记下，连同这次的留白与内容大小（拖动时用）。
    /// `offset` 是内容左上角在窗口里的位置，`size` 是窗口大小：带装饰的主题四边留白不等，不能拿一个边距通用（#707）。
    fn anchor(&self, offset: (i32, i32), size: (i32, i32), content: (i32, i32)) -> (i32, i32) {
        self.placement.offset.set(offset);
        self.placement.content.set(content);
        let anchor = self
            .placement
            .pos
            .get()
            .unwrap_or_else(|| default_anchor(offset, size));
        let anchor = clamp_anchor(anchor, content);
        self.placement.pos.set(Some(anchor));
        anchor
    }

    /// 按渲染器给的间隔起或改动画定时器；`None` 停。同一个 id 再 SetTimer 就是改间隔。
    fn schedule(&self, next_frame: Option<std::time::Duration>) {
        match next_frame {
            Some(interval) => {
                let ms = interval.as_millis().clamp(10, 1000) as u32;
                // SAFETY: 本线程建的窗口；定时器消息由 UI 线程的消息循环截下交给 animation_frame
                unsafe { SetTimer(Some(self.hwnd), ANIMATION_TIMER, ms, None) };
            }
            None => self.stop_animation(),
        }
    }

    fn stop_animation(&self) {
        // SAFETY: 没在跳时 KillTimer 返回错误，忽略
        let _ = unsafe { KillTimer(Some(self.hwnd), ANIMATION_TIMER) };
    }

    /// 这条消息是状态条的动画定时器。
    pub(super) fn is_animation_timer(&self, msg: &MSG) -> bool {
        msg.message == WM_TIMER && msg.hwnd == self.hwnd && msg.wParam.0 == ANIMATION_TIMER
    }

    /// 定时器每跳：要动画的下一帧贴在原处；播完就停。
    pub(super) fn animation_frame(&self) {
        let rendered = self
            .painter
            .borrow_mut()
            .as_mut()
            .and_then(|painter| painter.status_tick());
        let Some(rendered) = rendered else {
            self.stop_animation();
            return;
        };
        let Some(anchor) = self.placement.pos.get() else {
            self.stop_animation();
            return;
        };
        let offset = (rendered.content_x as i32, rendered.content_y as i32);
        let _ = layered::present(
            self.hwnd,
            &rendered.pixmap,
            (anchor.0 - offset.0, anchor.1 - offset.1),
        );
        self.schedule(rendered.next_frame);
    }

    /// GDI 画法：量各格、算内容尺寸、摆位置、合成贴上。
    fn render_gdi(&self) -> Result<()> {
        let theme = self.theme.borrow().clone();
        let margin = layered::shadow_margin(self.dpi.get());
        let cells = self.cells(&theme);
        let hdc = unsafe { GetDC(Some(self.hwnd)) };
        let sizes: Vec<SIZE> = cells
            .iter()
            .map(|cell| view::measure(hdc, cell.font, &cell.text))
            .collect();
        unsafe { ReleaseDC(Some(self.hwnd), hdc) };
        let line = sizes.iter().map(|size| size.cy).max().unwrap_or(0);
        // 每格：左右各一个 padding；格间一条细线。
        let widths: Vec<i32> = sizes
            .iter()
            .map(|size| size.cx + theme.padding * 2)
            .collect();
        let content = (widths.iter().sum::<i32>(), line + theme.padding);
        if content.0 <= 0 || content.1 <= 0 || cells.is_empty() {
            return Err(Error::from(E_INVALIDARG));
        }
        let mut right = 0;
        let bounds: Vec<(i32, StatusAction)> = cells
            .iter()
            .zip(&widths)
            .map(|(cell, width)| {
                right += width;
                (right, cell.action)
            })
            .collect();
        self.placement.cells_start.set(0);
        *self.placement.cells.borrow_mut() = bounds;
        let win_size = (content.0 + margin * 2, content.1 + margin * 2);
        let anchor = self.anchor((margin, margin), win_size, content);

        let separator = theme.pos_color;
        let inset = theme.padding / 2;
        layered::composite(
            self.hwnd,
            &Layered {
                content,
                margin,
                win_pos: (anchor.0 - margin, anchor.1 - margin),
                win_size,
                background: theme.background,
                corner_radius: theme.corner_radius,
                paint: &|hdc, client| {
                    unsafe { SetBkMode(hdc, TRANSPARENT) };
                    paint_cells(hdc, client, &cells, &sizes, &widths, separator, inset);
                },
            },
        )
    }
}

/// 每格文字居中；格与格之间一条上下留 `inset` 的细线。
fn paint_cells(
    hdc: HDC,
    client: RECT,
    cells: &[CellSpec],
    sizes: &[SIZE],
    widths: &[i32],
    separator: COLORREF,
    inset: i32,
) {
    let mut x = 0;
    for (index, ((cell, size), width)) in cells.iter().zip(sizes).zip(widths).enumerate() {
        if index > 0 {
            view::fill_rect(
                hdc,
                RECT {
                    left: x,
                    top: inset,
                    right: x + 1,
                    bottom: client.bottom - inset,
                },
                separator,
            );
        }
        let ox = x + (width - size.cx) / 2;
        let oy = (client.bottom - size.cy) / 2;
        view::draw_text(hdc, cell.font, cell.color, ox, oy, &cell.text);
        x += width;
    }
}

impl Drop for StatusBar {
    fn drop(&mut self) {
        PLACEMENTS.with(|map| map.borrow_mut().remove(&(self.hwnd.0 as isize)));
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// 首次出现的位置：窗口（含阴影）贴主显示器工作区右下角，留出边距；返回内容左上角。
fn default_anchor(offset: (i32, i32), size: (i32, i32)) -> (i32, i32) {
    let work = monitor::primary_work_area();
    let gap = ((EDGE_GAP * offset.0) / 16).max(EDGE_GAP);
    (
        work.right - gap - size.0 + offset.0,
        work.bottom - gap - size.1 + offset.1,
    )
}

/// 把内容区（不含阴影 / 装饰）夹进它中心所在显示器的工作区，能紧贴任务栏与屏幕边，阴影与装饰伸出去不算，同候选窗；
/// 按中心挑显示器，跨屏拖时过半才换屏。返回夹好的内容左上角。
fn clamp_anchor(anchor: (i32, i32), content: (i32, i32)) -> (i32, i32) {
    let work = monitor::work_area_near(POINT {
        x: anchor.0 + content.0 / 2,
        y: anchor.1 + content.1 / 2,
    });
    (
        anchor
            .0
            .clamp(work.left, (work.right - content.0).max(work.left)),
        anchor
            .1
            .clamp(work.top, (work.bottom - content.1).max(work.top)),
    )
}

fn placement_of(hwnd: HWND) -> Option<Rc<Placement>> {
    // clone 出来放开借用，再调回调。
    PLACEMENTS.with(|map| map.borrow().get(&(hwnd.0 as isize)).cloned())
}

pub(super) fn notify_foreground_changed(new_fg: HWND) {
    let placements: Vec<Rc<Placement>> =
        PLACEMENTS.with(|map| map.borrow().values().cloned().collect());
    for placement in placements {
        placement.foreground.on_foreground_changed(new_fg);
    }
}

/// 按下：拖动交给系统移动循环，没拖就是点击；点击不激活；拖动结束报位置。
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTCLIENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            let mut point = POINT::default();
            let _ = unsafe { GetCursorPos(&mut point) };
            if unsafe { DragDetect(hwnd, point) }.as_bool() {
                let _ = unsafe { ReleaseCapture() };
                unsafe {
                    SendMessageW(
                        hwnd,
                        WM_NCLBUTTONDOWN,
                        Some(WPARAM(HTCAPTION as usize)),
                        Some(LPARAM(0)),
                    )
                };
            } else if let Some(placement) = placement_of(hwnd) {
                // lparam 低 16 位是客户区 x（有符号）。
                placement.on_click((lparam.0 & 0xFFFF) as i16 as i32);
            }
            LRESULT(0)
        }
        // 按下吞掉（不让默认处理生出 WM_CONTEXTMENU），抬起时在鼠标处弹菜单。
        WM_RBUTTONDOWN => LRESULT(0),
        WM_RBUTTONUP => {
            let mut point = POINT::default();
            let _ = unsafe { GetCursorPos(&mut point) };
            if let Some(placement) = placement_of(hwnd) {
                placement.on_right_click((point.x, point.y));
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == fullscreen::TIMER_ID => {
            if let Some(placement) = placement_of(hwnd) {
                placement.foreground.poll_foreground_fallback();
                fullscreen::on_timer(
                    hwnd,
                    &placement.fullscreen_hidden,
                    placement.foreground.awaiting_confirm(),
                );
            }
            LRESULT(0)
        }
        WM_TIMER if wparam.0 == foreground::GRACE_TIMER_ID => {
            if let Some(placement) = placement_of(hwnd)
                && placement.on_grace_timer()
                && placement.fullscreen_hidden.get()
            {
                fullscreen::on_timer(hwnd, &placement.fullscreen_hidden, false);
            }
            LRESULT(0)
        }
        WM_MOVING => {
            if let Some(placement) = placement_of(hwnd) {
                // lparam 指向系统移动循环这一步算出的窗口矩形，改它就改了落点。
                placement.on_moving(unsafe { &mut *(lparam.0 as *mut RECT) });
            }
            LRESULT(1)
        }
        WM_EXITSIZEMOVE => {
            if let Some(placement) = placement_of(hwnd) {
                placement.on_moved();
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
