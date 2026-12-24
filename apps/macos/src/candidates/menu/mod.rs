//! 候选右键菜单的窗口：候选窗之上一块不抢焦点的面板，菜单由 `qingjian-render` 画成位图贴上去（与 Windows 同一份画法）。
//! 左上角贴着鼠标，下面 / 右边放不下就往上 / 往左翻；菜单可见期间临时监听全局与本进程鼠标按下，点在卡片内容区外即收起而不吞原点击；
//! 点中一项、敲键、候选窗重画或收起时也关掉。

mod view;

use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::rc::{Rc, Weak};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSEventMask, NSPanel, NSWindowLevel, NSWindowStyleMask,
};
use objc2_foundation::{NSOperationQueue, NSPoint, NSRect, NSSize};

use qingjian_platform::candidate_menu::MenuCard;

use super::window::{POPUP_MENU_LEVEL, collection_behavior};
use view::MenuView;

/// 比候选窗高一层，盖得住它。
const MENU_LEVEL: NSWindowLevel = POPUP_MENU_LEVEL + 1;

/// 点中一项时调，参数是那一项的编号。
pub type MenuPick = Rc<dyn Fn(u32)>;

/// 菜单可见期间临时挂着的全局 + 本进程鼠标按下监听器；释放时自动向 AppKit 注销。
struct OutsideMonitors {
    global: Option<Retained<AnyObject>>,
    local: Option<Retained<AnyObject>>,
}

impl Drop for OutsideMonitors {
    fn drop(&mut self) {
        if let Some(monitor) = self.global.take() {
            // SAFETY: `monitor` 由 `addGlobalMonitorForEventsMatchingMask_handler` 返回且仅注销一次。
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
        if let Some(monitor) = self.local.take() {
            // SAFETY: `monitor` 由 `addLocalMonitorForEventsMatchingMask_handler` 返回且仅注销一次。
            unsafe { NSEvent::removeMonitor(&monitor) };
        }
    }
}

struct MenuInner {
    panel: Retained<NSPanel>,
    view: Retained<MenuView>,
    /// 弹着的卡片的屏幕矩形；收着时为空。
    card: Cell<Option<MenuCard>>,
    /// 每次弹出单调递增的非零轮次号，防止旧轮次延迟清理或回调误关新一轮菜单。
    epoch: Cell<usize>,
    monitors: RefCell<Option<OutsideMonitors>>,
}

impl MenuInner {
    fn close(&self) {
        self.card.set(None);
        let removed = self.monitors.borrow_mut().take();
        drop(removed);
        if self.panel.isVisible() {
            self.panel.orderOut(None);
        }
        self.view.close();
    }

    fn install_monitors(self: &Rc<Self>, epoch: usize) {
        let mask =
            NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown | NSEventMask::OtherMouseDown;

        let weak_global = Rc::downgrade(self);
        let global_block = RcBlock::new(move |event: NonNull<NSEvent>| {
            // SAFETY: AppKit 传入的事件在回调期间有效
            dismiss_if_outside(&weak_global, epoch, unsafe { event.as_ref() });
        });
        let global = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(mask, &global_block);

        let weak_local = Rc::downgrade(self);
        let local_block = RcBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: AppKit 传入的事件在回调期间有效
            dismiss_if_outside(&weak_local, epoch, unsafe { event.as_ref() });
            // 始终原样透传事件，不吞掉对候选窗或本进程其他窗口的点击
            event.as_ptr()
        });
        // SAFETY: block 总是返回原始有效 `NSEvent` 指针，并在菜单关闭或 Drop 时注销。
        let local =
            unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(mask, &local_block) };

        if global.is_none() && local.is_none() {
            tracing::warn!("candidate menu outside-click monitors failed to install");
            return;
        }
        *self.monitors.borrow_mut() = Some(OutsideMonitors { global, local });
    }
}

pub struct MenuPanel {
    inner: Rc<MenuInner>,
}

impl MenuPanel {
    pub fn new(mtm: MainThreadMarker) -> Self {
        let view = MenuView::new(mtm);
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            mtm.alloc::<NSPanel>(),
            NSRect::new(NSPoint::ZERO, NSSize::new(120.0, 80.0)),
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setHidesOnDeactivate(false);
        panel.setAcceptsMouseMovedEvents(true);
        panel.setCollectionBehavior(collection_behavior());
        panel.setLevel(MENU_LEVEL);
        panel.setContentView(Some(&view));
        Self {
            inner: Rc::new(MenuInner {
                panel,
                view,
                card: Cell::new(None),
                epoch: Cell::new(0),
                monitors: RefCell::new(None),
            }),
        }
    }

    /// 在屏幕点 `at`（左下为原点）弹出菜单；`screen` 是那块屏幕的可见区域，`level` 随当前候选窗抬升。画不出来就不弹。
    pub fn open(
        &self,
        items: Vec<(u32, &'static str)>,
        at: NSPoint,
        screen: NSRect,
        dark: bool,
        level: NSWindowLevel,
        pick: MenuPick,
    ) {
        // 打开新一轮前先彻底收尾旧轮次与监听器
        self.inner.close();
        let epoch = next_epoch(self.inner.epoch.get());
        self.inner.epoch.set(epoch);

        let scale = self.inner.panel.backingScaleFactor() as f32;
        // 菜单按当前主题画：主题在 Host 里（热加载过的那份），拿不到就用控件的浅色 / 深色默认
        let style = crate::host::with(|h| {
            let id = h.settings.config().general.theme_id().to_owned();
            h.themes.resolve(&id, dark).menu_style(dark)
        })
        .unwrap_or_else(|| qingjian_render::MenuStyle::system(dark));

        // 选中菜单项后先通过 `MenuInner::close` 摘掉外部点击监听，再交回业务回调
        let weak_pick = Rc::downgrade(&self.inner);
        let wrapped_pick: MenuPick = Rc::new(move |id| {
            if let Some(inner) = weak_pick.upgrade() {
                inner.close();
            }
            pick(id);
        });

        let Some(bounds) = self.inner.view.open(items, style, scale, wrapped_pick) else {
            self.inner.close();
            return;
        };
        let content = bounds.content;
        // `MenuCard` 的 y 向下，屏幕坐标的 y 取负
        let card = MenuCard::place(
            (at.x, -at.y),
            (content.size.width, content.size.height),
            MenuCard {
                left: screen.origin.x,
                top: -(screen.origin.y + screen.size.height),
                right: screen.origin.x + screen.size.width,
                bottom: -screen.origin.y,
            },
        );
        let origin = NSPoint::new(
            card.left - content.origin.x,
            -card.bottom - content.origin.y,
        );
        self.inner
            .panel
            .setFrame_display(NSRect::new(origin, bounds.size), true);
        self.inner
            .view
            .setFrame(NSRect::new(NSPoint::ZERO, bounds.size));
        self.inner.panel.setLevel(level);
        self.inner.panel.orderFrontRegardless();
        if self.inner.panel.isVisible() {
            self.inner.card.set(Some(card));
            self.inner.install_monitors(epoch);
        }
    }

    pub fn close(&self) {
        self.inner.close();
    }

    pub fn is_open(&self) -> bool {
        self.inner.panel.isVisible()
    }
}

impl Drop for MenuPanel {
    fn drop(&mut self) {
        self.inner.close();
    }
}

/// 每次打开单调递增的非零轮次号。
fn next_epoch(current: usize) -> usize {
    let next = current.wrapping_add(1);
    if next == 0 { 1 } else { next }
}

/// 鼠标按下那一刻的屏幕坐标（左下为原点）；回调执行时鼠标可能已经移开，不能现取。
fn pressed_at(event: &NSEvent, mtm: MainThreadMarker) -> NSPoint {
    let point = event.locationInWindow();
    match event.window(mtm) {
        Some(window) => window.convertPointToScreen(point),
        // 别的进程的事件没有窗口，坐标本来就是屏幕坐标
        None => point,
    }
}

/// 收到外部鼠标按下时判断是否命中当前这一轮菜单外部：
/// 立即隐藏面板并清空快照，再把 `removeMonitor` 延后到主队列下一轮执行，避免在监听器回调栈内重入释放自身。
fn dismiss_if_outside(weak: &Weak<MenuInner>, epoch: usize, event: &NSEvent) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    if inner.epoch.get() != epoch {
        return;
    }
    let Some(card) = inner.card.get() else {
        return;
    };
    let point = pressed_at(event, inner.panel.mtm());
    if card.contains(point.x, -point.y) {
        return;
    }
    inner.card.set(None);
    if inner.panel.isVisible() {
        inner.panel.orderOut(None);
    }
    inner.view.close();
    let weak_cleanup = Rc::downgrade(&inner);
    let cleanup = RcBlock::new(move || {
        if let Some(inner) = weak_cleanup.upgrade()
            && inner.epoch.get() == epoch
        {
            let removed = inner.monitors.borrow_mut().take();
            drop(removed);
        }
    });
    let queue = NSOperationQueue::mainQueue();
    // SAFETY: `cleanup` 是有效的 `'static` block，提交到主队列并在同线程上释放。
    unsafe { queue.addOperationWithBlock(&cleanup) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_epoch_is_monotonic_and_never_zero() {
        let e1 = next_epoch(0);
        let e2 = next_epoch(e1);
        assert_eq!(e1, 1);
        assert_eq!(e2, 2);
        assert_eq!(next_epoch(usize::MAX), 1);
    }
}
