//! 候选窗口：非激活的浮动 NSPanel，跟随光标，内容由 [`CandidateView`] 绘制。

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBackingStoreType, NSColor, NSEvent, NSPanel, NSScreen, NSView, NSWindowCollectionBehavior,
    NSWindowLevel, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};
use qingjian_platform::placement::{CaretGaps, beside_caret_with_preference};
use qingjian_platform::{Appearance, CandidateRenderer, LayoutMode};

use super::backdrop::Backdrop;
use super::frame::Frame;
use super::key_hint::KeyHintPanel;
use super::screen_rect::{from_ns, to_ns};
use super::theme::Theme;
use super::view::{CandidateView, ClickHandler, PanelMouseHandler};

/// `kCGPopUpMenuWindowLevel`：浮在普通窗口和浮动面板之上，与系统输入法候选框同级。
pub(crate) const POPUP_MENU_LEVEL: NSWindowLevel = 101;

/// 候选窗高于高层级客户端窗口时的抬升余量：覆盖浮窗本体及同应用附带工具栏
/// （如 Snipaste 102/103、Snow Shot 1000/1002）。
const CLIENT_LEVEL_OFFSET: NSWindowLevel = 10;

/// 上限比 `kCGMaximumWindowLevel`（`i32::MAX - 16`）低 1 层，留给候选右键菜单（`level + 1`）。
const MAX_CANDIDATE_LEVEL: NSWindowLevel = (i32::MAX - 16 - 1) as NSWindowLevel;

/// 根据当前输入客户端的窗口层级计算候选窗目标层级：
/// 普通应用保持 `POPUP_MENU_LEVEL`（101），高层级浮窗（截图工具、悬浮词典等）动态抬升至其上方，
/// 离开高层级浮窗后自然回落到 101。
pub(crate) fn level_for_client(client_level: Option<NSWindowLevel>) -> NSWindowLevel {
    match client_level {
        Some(level) => level
            .saturating_add(CLIENT_LEVEL_OFFSET)
            .clamp(POPUP_MENU_LEVEL, MAX_CANDIDATE_LEVEL),
        None => POPUP_MENU_LEVEL,
    }
}

/// 候选窗口与光标行之间的间隙。
const CARET_GAP: f64 = 4.0;

/// 应用给不出光标位置时，拿鼠标位置当光标，按这个高度算一行。
const FALLBACK_LINE_HEIGHT: f64 = 16.0;

pub struct CandidateWindow {
    /// 面板本体。不在当前 Space 时会整个换新（见 [`Self::order_front_on_active_space`]）。
    panel: Retained<NSPanel>,

    /// 候选视图。
    view: Retained<CandidateView>,

    /// 面板的内容视图：候选视图装在里面，主题要系统材质时垫在它底下；换面板时整个搬过去。
    backdrop: Backdrop,

    /// 当前外观（跟随系统时为 `None`）；换面板时要重设。
    appearance: Option<Retained<NSAppearance>>,

    /// 当前面板层级（默认 `POPUP_MENU_LEVEL`）；换面板时要沿用。
    level: NSWindowLevel,

    /// 双拼键位提示，跟着候选窗显示与收起。
    key_hint: KeyHintPanel,

    /// 这一段（候选窗从显示到收起）用过的光标行：应用中途给不出光标时沿用它，不追着鼠标走（#167）。
    last_anchor: Option<NSRect>,

    /// 本次组句的窗口是否在光标上方，与竖排倒序开关无关。
    prefer_above: bool,

    /// 竖排窗口在光标上方时倒着排（配置 `[general] vertical_reverse_above`）。
    reverse_above: bool,

    /// 当前这一帧是否正按倒排显示在光标上方，供方向键翻转与下一帧复用。
    reversed: bool,

    /// 用来取屏幕尺寸。
    mtm: MainThreadMarker,
}

impl CandidateWindow {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let view = CandidateView::new(mtm, Theme::system_default());
        let backdrop = Backdrop::new(mtm, &view);
        let panel = build_panel(mtm, backdrop.container(), POPUP_MENU_LEVEL);
        Self {
            panel,
            view,
            backdrop,
            appearance: None,
            level: POPUP_MENU_LEVEL,
            key_hint: KeyHintPanel::new(mtm),
            last_anchor: None,
            prefer_above: false,
            reverse_above: false,
            reversed: false,
            mtm,
        }
    }

    /// 显示一帧。`anchor` 是光标行的屏幕矩形，组句中优先沿用上一帧所在的一侧。
    pub fn show(&mut self, mut frame: Frame, anchor: NSRect, composing: bool) {
        if !composing {
            self.reset_placement_preference();
        }
        self.view.close_menu();
        if frame.is_empty() {
            // 拼音只在行内显示时，无候选的空帧不代表组句结束。
            self.hide_panel();
            return;
        }
        let anchor = self.steady_anchor(anchor);
        let first_show = !self.panel.isVisible();
        // 倒着排不改窗口大小，按画出来的尺寸定位就知道该不该倒；只有换了边才重画
        let guess = should_reverse_above(
            self.reverse_above,
            self.view.layout(),
            frame.is_panel(),
            self.reversed,
        );
        frame.reversed = guess;
        let mut bounds = self.view.set_frame(&frame);
        let (content, above) = self.place(bounds.content.size, anchor);
        self.prefer_above = composing && above;
        let reversed = should_reverse_above(
            self.reverse_above,
            self.view.layout(),
            frame.is_panel(),
            above,
        );
        self.reversed = reversed;
        if reversed != guess {
            if first_show {
                // 首次弹出若猜错了上下边，先清掉渲染器记住的猜测帧，避免高亮从顶滑到底
                self.view.stop_animation();
            }
            frame.reversed = reversed;
            bounds = self.view.set_frame(&frame);
        }
        let keyboard = frame.keyboard;
        let material = self.view.material();
        let backdrop = self.backdrop.update(material, bounds);
        let origin = NSPoint::new(
            content.x - bounds.content.origin.x - backdrop.offset.x,
            content.y - bounds.content.origin.y - backdrop.offset.y,
        );
        self.panel
            .setFrame_display(NSRect::new(origin, backdrop.panel_size), true);
        self.order_front_on_active_space();
        self.apply_chrome();
        match keyboard {
            Some(keyboard) => {
                let (caret, screen) = self.caret(anchor);
                let candidate = NSRect::new(content, bounds.content.size);
                self.key_hint.show(&keyboard, candidate, caret, screen);
            }
            None => self.key_hint.hide(),
        }
        if !self.panel.isVisible() {
            tracing::warn!(
                ?anchor,
                ?origin,
                "candidate window still hidden after orderFront"
            );
        } else {
            tracing::debug!(
                ?anchor,
                ?origin,
                on_active_space = self.panel.isOnActiveSpace(),
                "candidate window shown"
            );
        }
    }

    /// 阴影与鼠标：系统绘制用系统阴影，青简渲染器的不透明主题把阴影画在位图里、系统材质主题由材质视图自带层阴影
    /// （关掉 `NSPanel` 系统阴影，避免 macOS 27 在 `NSGlassEffectView` 外圈叠出 1px 黑边）；
    /// 两种候选画法与符号面板都收鼠标，面板本身仍是 `NonactivatingPanel`，不会抢走应用的键盘焦点。
    fn apply_chrome(&self) {
        self.panel.setHasShadow(!self.view.uses_bitmap());
        self.panel.setIgnoresMouseEvents(false);
    }

    /// 结束这一段的位置偏好，不打断窗口显示。
    pub fn reset_placement_preference(&mut self) {
        self.prefer_above = false;
    }

    pub fn hide(&mut self) {
        self.reset_placement_preference();
        self.hide_panel();
    }

    fn hide_panel(&mut self) {
        self.last_anchor = None;
        self.reversed = false;
        self.view.close_menu();
        self.panel.orderOut(None);
        self.key_hint.hide();
        self.view.stop_animation();
    }

    /// 排到最前，并确认真在当前 Space 上；不在就换一块新面板。
    ///
    /// collection behavior 是「所有 Space + 全屏辅助」，可 macOS 26 上 WindowServer 只把面板绑到它创建时已有的 Space：
    /// 之后新开的全屏 Space（Zed 全屏就是一个）里没有它，候选框留在桌面那个 Space。用 CGS 查过，面板的 Space 列表只有桌面，
    /// 而同样设置新建的面板会绑到全部 Space；重设 collection behavior、收起再排前都不会让它重算，只有新建有用。
    /// `isOnActiveSpace` 能反映这个状态，所以每次显示后查一下，不在就把内容视图搬到新面板上。
    fn order_front_on_active_space(&mut self) {
        self.panel.orderFrontRegardless();
        if self.panel.isOnActiveSpace() {
            return;
        }
        let frame = self.panel.frame();
        self.panel.orderOut(None);
        let panel = build_panel(self.mtm, self.backdrop.container(), self.level);
        panel.setAppearance(self.appearance.as_deref());
        panel.setHasShadow(!self.view.uses_bitmap());
        panel.setIgnoresMouseEvents(false);
        panel.setFrame_display(frame, true);
        panel.orderFrontRegardless();
        self.panel = panel;
        tracing::warn!(
            recovered = self.panel.isOnActiveSpace(),
            "候选窗口不在当前 Space，已换新面板"
        );
    }

    /// 外观：跟随系统时不指定，否则强制浅色 / 深色。
    pub fn set_appearance(&mut self, mode: Appearance) {
        // SAFETY: 只读 AppKit 导出的常量名
        let name = unsafe {
            match mode {
                Appearance::System => None,
                Appearance::Light => Some(NSAppearanceNameAqua),
                Appearance::Dark => Some(NSAppearanceNameDarkAqua),
            }
        };
        let appearance = name.and_then(NSAppearance::appearanceNamed);
        self.panel.setAppearance(appearance.as_deref());
        self.key_hint.set_appearance(appearance.clone());
        self.appearance = appearance;
    }

    pub fn is_visible(&self) -> bool {
        self.panel.isVisible()
    }

    /// 更新候选窗及双拼键位提示窗的层级。
    pub fn set_level(&mut self, level: NSWindowLevel) {
        if self.level == level {
            return;
        }
        tracing::debug!(
            from = self.level,
            to = level,
            "candidate window level changed"
        );
        self.level = level;
        self.panel.setLevel(level);
        self.key_hint.set_level(level);
    }

    /// 键位提示窗口的不透明度（0–1）。
    pub fn set_key_hint_opacity(&mut self, opacity: f32) {
        self.key_hint.set_opacity(opacity);
    }

    /// 键位提示键盘的大小（1 为原大）。
    pub fn set_key_hint_size(&mut self, zoom: f32) {
        self.key_hint.set_zoom(zoom);
    }

    /// 竖排 / 横排。下一帧生效。
    pub fn set_layout(&self, layout: LayoutMode) {
        self.view.set_layout(layout);
    }

    /// 竖排窗口在光标上方时是否倒着排（配置 `[general] vertical_reverse_above`）。下一帧生效。
    pub fn set_reverse_above(&mut self, reverse: bool) {
        self.reverse_above = reverse;
        if !reverse {
            self.reversed = false;
        }
    }

    /// 候选窗口当前是否倒着排在光标上方（1 在最底）。
    pub fn reversed(&self) -> bool {
        self.reversed
    }

    /// 青简渲染器 / 系统绘制。下一帧生效。青简渲染器的阴影由主题画进位图，系统绘制用系统阴影；
    /// 两种画法都有点击区域并接收鼠标。
    pub fn set_renderer(&self, renderer: CandidateRenderer) {
        self.view.set_renderer(renderer);
        self.panel.setHasShadow(!self.view.uses_bitmap());
        self.panel.setIgnoresMouseEvents(false);
    }

    /// 点中候选或译词时调谁。
    pub fn set_click_handler(&self, handler: ClickHandler) {
        self.view.set_click_handler(handler);
    }

    /// 右键菜单开着（敲 Esc 先关它，不清输入）。
    pub fn menu_open(&self) -> bool {
        self.view.menu_open()
    }

    pub fn close_menu(&self) {
        self.view.close_menu();
    }

    /// 右键候选时问谁给菜单项、点中的项交给谁。
    pub fn set_menu_handlers(&self, handlers: super::view::MenuHandlers) {
        self.view.set_menu_handlers(handlers);
    }

    /// 符号面板里点中格子或标签时调谁。
    pub fn set_panel_mouse_handler(&self, handler: PanelMouseHandler) {
        self.view.set_panel_mouse_handler(handler);
    }

    /// 渲染器主题（按 `[general] theme` 从主题库取出的），只对青简渲染器生效。
    pub fn set_render_theme(&mut self, theme: qingjian_render::Theme) {
        self.key_hint.set_theme(theme.clone());
        self.view.set_render_theme(theme);
    }

    /// 候选窗字体（字族名，空为系统字体），只对青简渲染器生效。
    pub fn set_font(&self, font: &str) {
        self.view.set_font(font);
    }

    pub fn max_rows(&self) -> usize {
        self.view.theme().max_rows
    }

    pub fn highlight_colors(&self) -> (qingjian_render::Color, qingjian_render::Color) {
        self.view.highlight_colors()
    }

    /// 模式提示不沿用上次组句的光标，也不以鼠标冒充插入点。
    pub fn hint_origin(&self, size: NSSize, anchor: NSRect) -> Option<NSPoint> {
        if !anchor.size.height.is_finite() || anchor.size.height <= 0.0 {
            return None;
        }
        let screen = screen_containing(self.mtm, anchor.origin)?;
        Some(place_on_screen(size, anchor, screen, false).0)
    }

    /// 内容区左下角坐标与是否落在了光标上方：不出光标所在的那块屏幕。
    /// 光标矩形是零或落在所有屏幕之外（应用不支持、或给的是胡话）时以鼠标位置为准，至少落在用户看着的屏幕上。
    fn place(&self, size: NSSize, anchor: NSRect) -> (NSPoint, bool) {
        let (anchor, screen) = self.caret(anchor);
        place_on_screen(size, anchor, screen, self.prefer_above)
    }

    /// 应用给得出光标就用它并记下；给不出时沿用这一段记下的，一段里第一次就给不出才用鼠标位置，同样记下。
    fn steady_anchor(&mut self, anchor: NSRect) -> NSRect {
        let known = !(anchor.size.height == 0.0 && anchor.origin == NSPoint::ZERO)
            && screen_containing(self.mtm, anchor.origin).is_some();
        let anchor = match (known, self.last_anchor) {
            (true, _) => anchor,
            (false, Some(last)) => last,
            (false, None) => NSRect::new(
                NSEvent::mouseLocation(),
                NSSize::new(0.0, FALLBACK_LINE_HEIGHT),
            ),
        };
        self.last_anchor = Some(anchor);
        anchor
    }

    /// 光标行与它所在屏幕的可见区域。光标矩形是零或落在所有屏幕之外（应用不支持、或给的是胡话）时以鼠标位置为准。
    fn caret(&self, anchor: NSRect) -> (NSRect, NSRect) {
        match screen_containing(self.mtm, anchor.origin) {
            Some(screen) if !(anchor.size.height == 0.0 && anchor.origin == NSPoint::ZERO) => {
                (anchor, screen)
            }
            _ => {
                let mouse = NSEvent::mouseLocation();
                let anchor = NSRect::new(mouse, NSSize::new(0.0, FALLBACK_LINE_HEIGHT));
                (
                    anchor,
                    screen_containing(self.mtm, mouse)
                        .unwrap_or_else(|| main_screen_or_anywhere(self.mtm)),
                )
            }
        }
    }
}

/// 贴着光标行摆在下方，放不下放上方；`prefer_above` 时上方放得下就优先上方。
fn place_on_screen(
    size: NSSize,
    anchor: NSRect,
    screen: NSRect,
    prefer_above: bool,
) -> (NSPoint, bool) {
    let gaps = CaretGaps {
        below: CARET_GAP,
        above: CARET_GAP,
    };
    let placed = beside_caret_with_preference(
        from_ns(anchor),
        (size.width, size.height),
        gaps,
        from_ns(screen),
        prefer_above,
    );
    (to_ns(placed.rect).origin, placed.above)
}

/// 建一块面板并把内容视图装进去：无边框、不抢焦点、透明背景带系统阴影（用青简渲染器时再关）、
/// 接收鼠标但不激活应用，候选的两种绘制路径都支持点击与右键菜单。
fn build_panel(mtm: MainThreadMarker, view: &NSView, level: NSWindowLevel) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        mtm.alloc::<NSPanel>(),
        NSRect::new(NSPoint::ZERO, NSSize::new(200.0, 100.0)),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(true);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setIgnoresMouseEvents(false);
    // NSPanel 缺省在应用失活时自动隐藏；输入法进程从来不是前台应用，不能靠这个
    panel.setHidesOnDeactivate(false);
    panel.setCollectionBehavior(collection_behavior());
    // 不要 setFloatingPanel(true)：它会把层级改回 NSFloatingWindowLevel（3），全屏应用的 Space 里就看不见了；
    // 层级最后设，别被前面任何一项覆盖
    panel.setLevel(level);
    panel.setContentView(Some(view));
    panel
}

/// 面板的 Space 归属：出现在所有 Space 上、能与全屏应用同处一个 Space、Mission Control 里不动。
pub(super) fn collection_behavior() -> NSWindowCollectionBehavior {
    NSWindowCollectionBehavior::CanJoinAllSpaces
        | NSWindowCollectionBehavior::FullScreenAuxiliary
        | NSWindowCollectionBehavior::Stationary
}

/// 包含 `point` 的那块屏幕的可见区域；哪块都不包含返回 `None`。
fn screen_containing(mtm: MainThreadMarker, point: NSPoint) -> Option<NSRect> {
    let screens = NSScreen::screens(mtm);
    let hit = screens.iter().find(|screen| {
        let frame = screen.frame();
        point.x >= frame.origin.x
            && point.x < frame.origin.x + frame.size.width
            && point.y >= frame.origin.y
            && point.y < frame.origin.y + frame.size.height
    });
    hit.map(|screen| screen.visibleFrame())
}

/// 主屏的可见区域；连主屏都没有时不限制。
fn main_screen_or_anywhere(mtm: MainThreadMarker) -> NSRect {
    NSScreen::mainScreen(mtm)
        .map(|s| s.visibleFrame())
        .unwrap_or_else(|| {
            NSRect::new(
                NSPoint::new(f64::MIN / 2.0, f64::MIN / 2.0),
                NSSize::new(f64::MAX, f64::MAX),
            )
        })
}

/// 只有在开关启用、竖排、不是符号面板、且窗口放到了光标上方时，候选才倒着排（#293）。
fn should_reverse_above(
    enabled: bool,
    layout: LayoutMode,
    is_panel: bool,
    placed_above: bool,
) -> bool {
    enabled && layout == LayoutMode::Vertical && !is_panel && placed_above
}

#[cfg(test)]
mod tests {
    use objc2_app_kit::NSWindowLevel;
    use qingjian_platform::LayoutMode;

    use super::{MAX_CANDIDATE_LEVEL, POPUP_MENU_LEVEL, level_for_client, should_reverse_above};

    #[test]
    fn caret_hint_fits_the_caret_screen() {
        use objc2_foundation::{NSPoint, NSRect, NSSize};
        let size = NSSize::new(32.0, 32.0);
        let screen = NSRect::new(NSPoint::new(-1000.0, 40.0), NSSize::new(1000.0, 740.0));
        let place = |x, y| {
            let caret = NSRect::new(NSPoint::new(x, y), NSSize::new(0.0, 20.0));
            super::place_on_screen(size, caret, screen, false)
        };
        assert_eq!(place(-800.0, 300.0), (NSPoint::new(-800.0, 264.0), false));
        assert_eq!(place(-5.0, 42.0), (NSPoint::new(-32.0, 66.0), true));
    }

    #[test]
    fn level_for_client_keeps_default_for_normal_and_missing_clients() {
        assert_eq!(level_for_client(None), POPUP_MENU_LEVEL);
        assert_eq!(level_for_client(Some(0)), POPUP_MENU_LEVEL);
        assert_eq!(level_for_client(Some(3)), POPUP_MENU_LEVEL);
        assert_eq!(level_for_client(Some(25)), POPUP_MENU_LEVEL);
        assert_eq!(level_for_client(Some(91)), POPUP_MENU_LEVEL);
        assert_eq!(level_for_client(Some(-1000)), POPUP_MENU_LEVEL);
    }

    #[test]
    fn level_for_client_elevates_above_screenshot_and_palette_overlays() {
        // 悬浮面板与截图工具（Snipaste 102/103、Snow Shot 1000/1002）
        assert_eq!(level_for_client(Some(101)), 111);
        assert!(level_for_client(Some(102)) > 103);
        assert!(level_for_client(Some(1000)) > 1002);
    }

    #[test]
    fn level_for_client_clamps_extreme_values_without_overflow() {
        assert_eq!(level_for_client(Some(NSWindowLevel::MIN)), POPUP_MENU_LEVEL);
        assert_eq!(
            level_for_client(Some(i32::MAX as NSWindowLevel)),
            MAX_CANDIDATE_LEVEL
        );
        assert_eq!(
            level_for_client(Some(NSWindowLevel::MAX)),
            MAX_CANDIDATE_LEVEL
        );
    }

    #[test]
    fn reverse_above_requires_enabled_vertical_candidate_list_above_cursor() {
        assert!(should_reverse_above(
            true,
            LayoutMode::Vertical,
            false,
            true
        ));
        assert!(!should_reverse_above(
            false,
            LayoutMode::Vertical,
            false,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Horizontal,
            false,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Vertical,
            true,
            true
        ));
        assert!(!should_reverse_above(
            true,
            LayoutMode::Vertical,
            false,
            false
        ));
    }
}
