//! 中 / 英与大小写切换时的提示：一个不抢焦点的小浮窗，显示「中」「英」或「En」等，一秒后自动收。
//!
//! 和候选窗同一层级、同样出现在所有 Space 上；不参与激活（`orderFrontRegardless`），不碰鼠标。

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSBackingStoreType, NSBezierPath, NSColor, NSEvent, NSFont,
    NSFontAttributeName, NSForegroundColorAttributeName, NSPanel, NSScreen, NSView,
    NSWindowCollectionBehavior, NSWindowLevel, NSWindowStyleMask,
};
use objc2_foundation::{
    NSAttributedString, NSDictionary, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize,
    NSString, NSTimer,
};

use crate::candidates::{CandidateWindow, POPUP_MENU_LEVEL};
use qingjian_render::Color;

/// 浮窗高度与最小宽度（点）。文字更长时按文字加两侧内边距撑宽。
const BOX_HEIGHT: f64 = 56.0;

const MIN_WIDTH: f64 = 56.0;

/// 文字两侧的内边距。
const PAD: f64 = 16.0;

/// 与屏幕上边缘、右边缘的间距。
const MARGIN: f64 = 14.0;

/// 显示多久（秒）。
const SHOW_SECONDS: f64 = 0.9;

/// 字号。
const FONT_SIZE: f64 = 24.0;

/// 角半径。
const CORNER: f64 = 12.0;

/// 光标旁的提示缩小到一行字附近的大小。
const HINT_HEIGHT: f64 = 32.0;

type Palette = (Color, Color);

/// 中 / 英与大小写提示窗。
pub struct ModeOsd {
    pub pending: Option<&'static str>,

    panel: Retained<NSPanel>,

    view: Retained<ModeOsdView>,

    /// 收起用的定时器；显示期间有值。
    timer: Option<Retained<NSTimer>>,

    /// 当前面板层级（与候选窗同步，见 `candidates/window.rs`）。
    level: NSWindowLevel,

    mtm: MainThreadMarker,
}

impl ModeOsd {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let view = ModeOsdView::new(mtm);
        let panel = build_panel(mtm, &view);
        Self {
            pending: None,
            panel,
            view,
            timer: None,
            level: POPUP_MENU_LEVEL,
            mtm,
        }
    }

    /// 同步到当前输入客户端对应的窗口层级，确保在截图标注等高层级浮窗里切中英也能看到提示。
    pub fn set_level(&mut self, level: NSWindowLevel) {
        if self.level == level {
            return;
        }
        self.level = level;
        self.panel.setLevel(level);
    }

    /// 显示一段文字（「中」「英」或「En」等）；已经在显示就换字并重新计时。
    pub fn show(&mut self, text: &'static str, hint: Option<(&CandidateWindow, Option<NSRect>)>) {
        self.pending = None;
        let colors = hint.map(|(window, _)| window.highlight_colors());
        let size = if hint.is_some() {
            NSSize::new(HINT_HEIGHT, HINT_HEIGHT)
        } else {
            let width = attributed(text, &text_font(text, false), &NSColor::whiteColor())
                .size()
                .width;
            NSSize::new((width + PAD * 2.0).max(MIN_WIDTH), BOX_HEIGHT)
        };
        let origin = hint
            .and_then(|(window, anchor)| window.hint_origin(size, anchor?))
            .or_else(|| self.corner(size));
        let Some(origin) = origin else { return };
        self.view.ivars().content.set((text, colors));
        self.panel.setFrame_display(NSRect::new(origin, size), true);
        self.panel.orderFrontRegardless();
        self.view.setNeedsDisplay(true);
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
        let target = OsdTicker::new(self.mtm);
        let timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                SHOW_SECONDS,
                &target,
                sel!(tick:),
                None,
                false,
            )
        };
        self.timer = Some(timer);
    }

    /// 收起来（没在显示时是空操作）。
    pub fn hide(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.invalidate();
        }
        self.panel.orderOut(None);
    }

    /// 候选窗弹出时不让光标旁的提示挡住候选，右上角的常规提示不受影响。
    pub fn hide_caret_hint(&mut self) {
        if self.timer.is_some() && self.view.ivars().content.get().1.is_some() {
            self.hide();
        }
    }

    fn corner(&self, size: NSSize) -> Option<NSPoint> {
        let mouse = NSEvent::mouseLocation();
        let screens = NSScreen::screens(self.mtm);
        let screen = screens
            .iter()
            .find(|screen| {
                let frame = screen.frame();
                mouse.x >= frame.origin.x
                    && mouse.x < frame.origin.x + frame.size.width
                    && mouse.y >= frame.origin.y
                    && mouse.y < frame.origin.y + frame.size.height
            })
            .or_else(|| NSScreen::mainScreen(self.mtm));
        let visible = screen?.visibleFrame();
        Some(NSPoint::new(
            visible.origin.x + visible.size.width - size.width - MARGIN,
            visible.origin.y + visible.size.height - size.height - MARGIN,
        ))
    }
}

fn text_font(text: &str, compact: bool) -> Retained<NSFont> {
    // 双字母略缩小，切换语言时保持提示框大小不变。
    NSFont::boldSystemFontOfSize(match (compact, text) {
        (false, _) => FONT_SIZE,
        (true, "En") => 16.0,
        _ => 18.0,
    })
}

fn ns_color(c: Color) -> Retained<NSColor> {
    let channel = |v: u8| f64::from(v) / 255.0;
    NSColor::colorWithSRGBRed_green_blue_alpha(
        channel(c.r),
        channel(c.g),
        channel(c.b),
        channel(c.a),
    )
}

/// 字体 + 前景色的属性串（同 `candidates/view` 里的写法）。
fn attributed(text: &str, font: &NSFont, color: &NSColor) -> Retained<NSAttributedString> {
    // SAFETY: 只读 AppKit 导出的属性名常量
    let (keys, objects): (Vec<&NSString>, Vec<&AnyObject>) = unsafe {
        (
            vec![NSFontAttributeName, NSForegroundColorAttributeName],
            vec![font, color],
        )
    };
    let attributes = NSDictionary::from_slices(&keys, &objects);
    unsafe { NSAttributedString::new_with_attributes(&NSString::from_str(text), &attributes) }
}

fn build_panel(mtm: MainThreadMarker, view: &ModeOsdView) -> Retained<NSPanel> {
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        mtm.alloc::<NSPanel>(),
        NSRect::new(NSPoint::ZERO, NSSize::new(MIN_WIDTH, BOX_HEIGHT)),
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    // 圆角方块自己画，不要系统阴影
    panel.setHasShadow(false);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setIgnoresMouseEvents(true);
    // 输入法进程从来不是前台应用，别让它失活时自动隐藏
    panel.setHidesOnDeactivate(false);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
    panel.setLevel(POPUP_MENU_LEVEL);
    panel.setContentView(Some(view));
    panel
}

struct Ivars {
    content: Cell<(&'static str, Option<Palette>)>,
}

define_class!(
    // SAFETY: NSView 允许子类化；没有实现 Drop。
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct ModeOsdView;

    impl ModeOsdView {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, _dirty: NSRect) {
            let bounds = self.bounds();
            let (text, colors) = self.ivars().content.get();
            let (background, foreground, radius) = match colors {
                Some((bg, fg)) => (ns_color(bg), ns_color(fg), 8.0),
                None => (NSColor::colorWithSRGBRed_green_blue_alpha(0.12, 0.12, 0.13, 0.78), NSColor::whiteColor(), CORNER),
            };
            background.set();
            NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(bounds, radius, radius).fill();
            let string = attributed(text, &text_font(text, colors.is_some()), &foreground);
            let size = string.size();
            string.drawAtPoint(NSPoint::new(
                (bounds.size.width - size.width) / 2.0,
                (bounds.size.height - size.height) / 2.0,
            ));
        }
    }
);

impl ModeOsdView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(Ivars {
            content: Cell::new(("", None)),
        });
        unsafe { msg_send![super(this), init] }
    }
}

define_class!(
    // SAFETY: NSObject 没有子类化要求；没有实现 Drop。
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct OsdTicker;

    impl OsdTicker {
        #[unsafe(method(tick:))]
        fn tick(&self, _timer: Option<&AnyObject>) {
            // 定时器回调是 ObjC 运行时直接调的，panic 不能穿出去
            if crate::imk::catch_panic("中英提示收起", || crate::host::with(|h| h.osd.hide()))
                .is_none()
            {
                crate::imk::recover_from_panic(None);
            }
        }
    }

    unsafe impl NSObjectProtocol for OsdTicker {}
);

impl OsdTicker {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}
