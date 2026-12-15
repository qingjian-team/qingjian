//! 系统材质：主题写了 `material` 时垫在候选位图底下的那层系统视图，大小与圆角跟着内容区走。
//!
//! 面板的内容视图是一个空容器，里面材质视图在下、候选视图在上。阴影直接画在材质视图的图层上
//! （`NSShadow`，面板关掉 `setHasShadow`）：在 macOS 27.2 SDK 下，透明无边框 `NSPanel` 开系统阴影会在
//! `NSGlassEffectView` / `NSVisualEffectView` 外圈叠出一条 1px 死黑描边；使用层阴影并在面板四周留透明边可避免。
//! 玻璃用 macOS 26 的 `NSGlassEffectView`，更早的系统没有这个类，退回毛玻璃 `NSVisualEffectView`。
//! 新玻璃会随背后内容变深变浅，并改它里面内容的外观。主题写了 `appearance: "auto"` 时玻璃里放一个不画东西的探针，
//! 候选视图按探针的深浅取主题，文字跟着反色；没写时要材质跟锁定的外观或系统外观走，可新玻璃不认设给它的外观
//! （macOS 26.6 实测，压在深色背景上照样变深），所以换成毛玻璃再钉外观。

use std::cell::RefCell;

use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, Bool};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSBezierPath, NSBox, NSBoxType, NSColor, NSGlassEffectView, NSImage, NSImageResizingMode,
    NSShadow, NSTitlePosition, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindowOrderingMode, NSWorkspace,
};
use objc2_foundation::{NSArray, NSEdgeInsets, NSPoint, NSRect, NSSize};
use qingjian_render::{Material, MaterialBacking};

use super::bounds::ViewBounds;
use super::view::CandidateView;

/// 系统材质层阴影在面板四周留出的透明边（点），确保模糊半径 12、下偏 4 的阴影完整衰减不被裁切。
const SHADOW_PAD_X: f64 = 28.0;
const SHADOW_PAD_TOP: f64 = 24.0;
const SHADOW_PAD_BOTTOM: f64 = 32.0;

/// 材质布局结果：面板总尺寸与候选视图在面板容器里的左下角偏移（窗口按它抵消，保持内容区紧贴光标）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BackdropLayout {
    pub panel_size: NSSize,
    pub offset: NSPoint,
}

pub struct ProbeIvars {
    /// 外观变了叫它重画。
    candidate: RefCell<Weak<CandidateView>>,
}

define_class!(
    // SAFETY: NSView 允许子类化；没有实现 Drop。
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ProbeIvars]
    struct AppearanceProbe;

    impl AppearanceProbe {
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance_changed(&self) {
            // SAFETY: 调父类的同名方法，无参数
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            let dark = self.effectiveAppearance().name().to_string().contains("Dark");
            tracing::debug!(dark, "玻璃随背后内容换了外观");
            if let Some(candidate) = self.ivars().candidate.borrow().load() {
                candidate.setNeedsDisplay(true);
            }
        }
    }
);

impl AppearanceProbe {
    fn new(mtm: MainThreadMarker, candidate: &CandidateView) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ProbeIvars {
            candidate: RefCell::new(Weak::from(candidate)),
        });
        // SAFETY: NSView 的指定初始化方法
        unsafe { msg_send![super(this), initWithFrame: NSRect::ZERO] }
    }
}

pub struct Backdrop {
    /// 面板的内容视图。
    container: Retained<NSView>,

    /// 候选视图：材质视图插在它下面。
    candidate: Retained<CandidateView>,

    /// 正垫着的材质视图，连同它的种类与圆角（点）。
    installed: Option<Installed>,
}

struct Installed {
    material: Material,

    radius: f64,

    /// 文字跟着材质反色时玻璃里的探针。
    probe: Option<Retained<AppearanceProbe>>,

    view: MaterialView,
}

enum MaterialView {
    Solid(Retained<NSBox>),

    Glass(Retained<NSGlassEffectView>),

    Blur(Retained<NSVisualEffectView>),
}

impl MaterialView {
    fn as_view(&self) -> &NSView {
        match self {
            Self::Solid(view) => view,
            Self::Glass(view) => view,
            Self::Blur(view) => view,
        }
    }
}

impl Backdrop {
    pub fn new(mtm: MainThreadMarker, candidate: &Retained<CandidateView>) -> Self {
        let container = NSView::initWithFrame(NSView::alloc(mtm), candidate.frame());
        container.addSubview(candidate);
        Self {
            container,
            candidate: candidate.clone(),
            installed: None,
        }
    }

    /// 装进面板的内容视图。
    pub fn container(&self) -> &NSView {
        &self.container
    }

    /// 按这一帧垫材质并排好材质视图与候选视图；返回面板应有的尺寸及候选视图偏移（`None` 撤掉材质、无留边）。
    pub fn update(
        &mut self,
        material: Option<MaterialBacking>,
        bounds: ViewBounds,
    ) -> BackdropLayout {
        let layout = backdrop_layout(bounds.size, material.is_some());
        self.candidate
            .setFrame(NSRect::new(layout.offset, bounds.size));
        let Some(mut backing) = material else {
            if let Some(installed) = self.installed.take() {
                installed.view.as_view().removeFromSuperview();
                self.candidate.set_appearance_source(None);
            }
            return layout;
        };
        if backing.kind == Material::Glass && !backing.follows_backdrop {
            backing.kind = Material::Blur;
        }
        let (solid, contrast) = display_preferences();
        let reusable = self.installed.as_ref().is_some_and(|installed| {
            installed.material == backing.kind
                && matches!(installed.view, MaterialView::Solid(_)) == solid
        });
        if !reusable {
            if let Some(installed) = self.installed.take() {
                installed.view.as_view().removeFromSuperview();
                self.candidate.set_appearance_source(None);
            }
            let view = build(self.container.mtm(), backing.kind, solid);
            self.container.addSubview_positioned_relativeTo(
                view.as_view(),
                NSWindowOrderingMode::Below,
                Some(&self.candidate),
            );
            self.installed = Some(Installed {
                material: backing.kind,
                radius: -1.0,
                probe: None,
                view,
            });
        }
        let Some(installed) = &mut self.installed else {
            return layout;
        };
        let view = installed.view.as_view();
        let material_frame = NSRect::new(
            NSPoint::new(
                layout.offset.x + bounds.content.origin.x,
                layout.offset.y + bounds.content.origin.y,
            ),
            bounds.content.size,
        );
        view.setFrame(material_frame);
        let radius = f64::from(backing.radius);
        if installed.radius != radius {
            installed.radius = radius;
            match &installed.view {
                MaterialView::Solid(view) => view.setCornerRadius(radius),
                MaterialView::Glass(view) => view.setCornerRadius(radius),
                MaterialView::Blur(view) => view.setMaskImage(Some(&rounded_mask(radius))),
            }
        }
        match (&installed.view, backing.follows_backdrop) {
            (MaterialView::Glass(glass), true) => {
                if installed.probe.is_none() {
                    let probe = AppearanceProbe::new(self.container.mtm(), &self.candidate);
                    glass.setContentView(Some(&probe));
                    self.candidate
                        .set_appearance_source(Some(Retained::into_super(probe.clone())));
                    installed.probe = Some(probe);
                }
                glass.setAppearance(None);
            }
            _ => {
                if installed.probe.take().is_some() {
                    if let MaterialView::Glass(glass) = &installed.view {
                        glass.setContentView(None);
                    }
                    self.candidate.set_appearance_source(None);
                }
                let dark = backing
                    .locked_dark
                    .unwrap_or_else(|| is_dark(&self.container.effectiveAppearance()));
                view.setAppearance(named(dark).as_deref());
                if let MaterialView::Solid(solid) = &installed.view {
                    view.effectiveAppearance()
                        .performAsCurrentDrawingAppearance(&block2::StackBlock::new(|| {
                            let space = objc2_app_kit::NSColorSpace::sRGBColorSpace();
                            let background = NSColor::windowBackgroundColor();
                            let background = background
                                .colorUsingColorSpace(&space)
                                .unwrap_or(background);
                            solid.setFillColor(&background.colorWithAlphaComponent(1.0));
                            let label = NSColor::labelColor();
                            solid.setBorderColor(
                                &label.colorUsingColorSpace(&space).unwrap_or(label),
                            );
                            solid.setBorderWidth(if contrast { 1.0 } else { 0.0 });
                        }));
                }
            }
        }
        layout
    }
}

/// 按是否垫了系统材质算面板总尺寸与候选视图偏移：垫材质时四周留出层阴影空间，不垫时原样铺满。
fn backdrop_layout(view_size: NSSize, has_material: bool) -> BackdropLayout {
    if !has_material {
        return BackdropLayout {
            panel_size: view_size,
            offset: NSPoint::ZERO,
        };
    }
    BackdropLayout {
        panel_size: NSSize::new(
            view_size.width + SHADOW_PAD_X * 2.0,
            view_size.height + SHADOW_PAD_TOP + SHADOW_PAD_BOTTOM,
        ),
        offset: NSPoint::new(SHADOW_PAD_X, SHADOW_PAD_BOTTOM),
    }
}

/// 材质视图自带的柔和层阴影，替代 `NSPanel::setHasShadow(true)` 以避免 macOS 27 外圈 1px 黑边。
fn material_shadow() -> Retained<NSShadow> {
    let shadow = NSShadow::new();
    shadow.setShadowOffset(NSSize::new(0.0, -4.0));
    shadow.setShadowBlurRadius(12.0);
    let color = NSColor::colorWithCalibratedWhite_alpha(0.0, 0.22);
    shadow.setShadowColor(Some(&color));
    shadow
}

/// 外观是不是深色。
fn is_dark(appearance: &NSAppearance) -> bool {
    // SAFETY: 只读 AppKit 导出的常量名
    let names = unsafe { NSArray::from_slice(&[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]) };
    let matched = appearance.bestMatchFromAppearancesWithNames(&names);
    // SAFETY: 同上
    matched.is_some_and(|name| unsafe { name.isEqualToString(NSAppearanceNameDarkAqua) })
}

/// 浅色 / 深色的系统外观。
fn named(dark: bool) -> Option<Retained<NSAppearance>> {
    // SAFETY: 只读 AppKit 导出的常量名
    let name = unsafe {
        if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    NSAppearance::appearanceNamed(name)
}

/// 系统显示偏好：`(不透明底, 增强对比度)`。「增强对比度」也要不透明底，轮廓画在底色上才清楚。
fn display_preferences() -> (bool, bool) {
    let workspace = NSWorkspace::sharedWorkspace();
    let contrast = workspace.accessibilityDisplayShouldIncreaseContrast();
    (
        contrast || workspace.accessibilityDisplayShouldReduceTransparency(),
        contrast,
    )
}

/// 建材质视图：`solid` 时用不透明的 `NSBox`；玻璃要系统有 `NSGlassEffectView`（macOS 26 起），没有就退回毛玻璃；阴影画在材质视图图层上。
fn build(mtm: MainThreadMarker, material: Material, solid: bool) -> MaterialView {
    let frame = NSRect::ZERO;
    if solid {
        let view = NSBox::initWithFrame(NSBox::alloc(mtm), frame);
        view.setBoxType(NSBoxType::Custom);
        view.setTitlePosition(NSTitlePosition::NoTitle);
        view.setContentViewMargins(NSSize::ZERO);
        view.setTransparent(false);
        view.setWantsLayer(true);
        view.setShadow(Some(&material_shadow()));
        return MaterialView::Solid(view);
    }
    if material == Material::Glass && AnyClass::get(c"NSGlassEffectView").is_some() {
        let view = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), frame);
        view.setWantsLayer(true);
        view.setShadow(Some(&material_shadow()));
        return MaterialView::Glass(view);
    }
    let view = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), frame);
    view.setMaterial(NSVisualEffectMaterial::Popover);
    view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    // 输入法进程从不在前台，跟随窗口激活状态的话材质会一直是失活的灰
    view.setState(NSVisualEffectState::Active);
    view.setWantsLayer(true);
    view.setShadow(Some(&material_shadow()));
    MaterialView::Blur(view)
}

/// 毛玻璃的圆角遮罩：一个 `2r + 1` 见方的圆角块，四角按 `r` 切成九宫格拉伸到视图大小。
fn rounded_mask(radius: f64) -> Retained<NSImage> {
    let side = radius * 2.0 + 1.0;
    let draw = RcBlock::new(move |rect: NSRect| -> Bool {
        NSColor::blackColor().set();
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(rect, radius, radius).fill();
        Bool::YES
    });
    let image =
        NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(side, side), false, &draw);
    image.setCapInsets(NSEdgeInsets {
        top: radius,
        left: radius,
        bottom: radius,
        right: radius,
    });
    image.setResizingMode(NSImageResizingMode::Stretch);
    image
}

#[cfg(test)]
mod tests {
    use objc2_foundation::{NSPoint, NSSize};

    use super::{BackdropLayout, SHADOW_PAD_BOTTOM, SHADOW_PAD_TOP, SHADOW_PAD_X, backdrop_layout};

    #[test]
    fn pads_panel_only_when_material_is_active() {
        let size = NSSize::new(240.0, 64.0);
        assert_eq!(
            backdrop_layout(size, false),
            BackdropLayout {
                panel_size: size,
                offset: NSPoint::ZERO,
            }
        );
        assert_eq!(
            backdrop_layout(size, true),
            BackdropLayout {
                panel_size: NSSize::new(
                    240.0 + SHADOW_PAD_X * 2.0,
                    64.0 + SHADOW_PAD_TOP + SHADOW_PAD_BOTTOM,
                ),
                offset: NSPoint::new(SHADOW_PAD_X, SHADOW_PAD_BOTTOM),
            }
        );
    }
}
