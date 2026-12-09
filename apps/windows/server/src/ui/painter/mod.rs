//! 青简渲染器在 Windows 壳里的落地：字体库 + 渲染器一份，候选窗口与状态条共用（字形缓存共享）。
//! 配置 `[general] renderer = "system"` 时没有它，两个窗口走原来的 GDI 画法（过渡期退路）。

use std::cell::RefCell;
use std::rc::Rc;

use qingjian_platform::{CandidateRenderer, LayoutMode};
use qingjian_render::{
    FontLibrary, Frame, Layout, Mode, Rendered, RenderedStatus, Renderer, StatusCell, TextSizes,
    Theme, ThemeLibrary, UiFont, system_fonts,
};

use super::layered::backdrop;
use crate::dispatch::RenderSettings;

/// UI 线程上共享的渲染器；`None` = 系统绘制。
pub(super) type SharedPainter = Rc<RefCell<Option<Painter>>>;

pub(super) struct Painter {
    /// 渲染器（字体库随它）。
    renderer: Renderer,

    /// 建它时用的字族名（空为系统字体），设置没变就不重建。
    font: String,

    /// 主题（浅色那一份，画的时候按外观取深浅）。
    theme: Theme,

    /// 竖排窗口在光标上方时倒着排（`[general] vertical_reverse_above`）；只有青简渲染器画得了。
    pub(super) reverse_above: bool,

    /// 这一帧要盖在右上角的色块（`vcol` 的预览）；`None` 不盖。
    ///
    /// 存在画家上而不是只用一次：候选窗有入场动画，第一帧画完还要靠 [`Self::tick`] 一帧帧重画，
    /// 那几帧也得盖上，否则色块一闪就没。
    swatch: Option<[u8; 4]>,
}

impl Painter {
    /// `font` 是用户选的字族名，空为系统字体；没装就回到系统字体。字体库加载失败返回 `None`，调用方退回 GDI。
    fn new(font: &str) -> Option<Self> {
        let started = std::time::Instant::now();
        let library = if font.is_empty() {
            FontLibrary::system("zh-CN")
        } else {
            let ui_font = UiFont {
                family: font.to_owned(),
                files: system_fonts::family_files(font),
            };
            FontLibrary::with_ui_font("zh-CN", &ui_font)
        };
        let library = match library {
            Ok(library) => library,
            Err(error) => {
                tracing::warn!(%error, "渲染器字体库加载失败，候选窗口与状态条退回 GDI 绘制");
                return None;
            }
        };
        tracing::info!(
            elapsed = ?started.elapsed(),
            font = library.ui_family(),
            "候选窗口与状态条使用青简渲染器"
        );
        let mut renderer = Renderer::new(library);
        renderer.set_material_corner_radius(Some(backdrop::CORNER_RADIUS));
        Some(Self {
            renderer,
            font: font.to_owned(),
            theme: Theme::light(),
            reverse_above: false,
            swatch: None,
        })
    }

    /// 按设置建 / 换 / 撤渲染器。
    pub(super) fn configure(shared: &SharedPainter, settings: &RenderSettings) {
        let mut painter = shared.borrow_mut();
        match settings.renderer {
            CandidateRenderer::Qingjian => {
                if painter.as_ref().map(|p| p.font.as_str())
                    != Some(settings.fonts.candidate.as_str())
                {
                    *painter = Self::new(&settings.fonts.candidate);
                }
                // 设置变了才会走到这里（含主题文件的戳），每次都从主题目录重读
                if let Some(painter) = painter.as_mut() {
                    let themes =
                        ThemeLibrary::load(qingjian_platform::dirs::themes_dir().as_deref());
                    let (candidate, annotation) = settings.font_sizes;
                    painter.theme = themes
                        .resolve(&settings.theme, false)
                        .with_text_sizes(TextSizes {
                            candidate: candidate.get(),
                            annotation: annotation.get(),
                        })
                        .with_text_weights(settings.weights)
                        .with_user_fonts(settings.fonts.clone())
                        .with_animations(settings.animations);
                    painter.reverse_above = settings.reverse_above;
                    painter
                        .renderer
                        .load_theme_fonts(&painter.theme, system_fonts::family_files);
                }
            }
            CandidateRenderer::System => {
                if painter.is_some() {
                    tracing::info!("候选窗口与状态条切回 GDI 绘制");
                    *painter = None;
                }
            }
        }
    }

    /// 画一帧候选窗口；`dpi` 96 为 100%。失败记日志返回 `None`，调用方退回 GDI。
    pub(super) fn render_frame(
        &mut self,
        frame: &Frame,
        layout: LayoutMode,
        dark: bool,
        dpi: u32,
        swatch: Option<[u8; 4]>,
    ) -> Option<Rendered> {
        let layout = match layout {
            LayoutMode::Vertical => Layout::Vertical,
            LayoutMode::Horizontal => Layout::Horizontal,
        };
        let started = std::time::Instant::now();
        self.renderer.set_reduce_motion(reduce_motion());
        let rendered = self
            .renderer
            .render(frame, layout, &self.theme.with_dark(dark), scale(dpi))
            .inspect_err(|error| tracing::warn!(%error, "候选窗渲染失败"))
            .ok()?;
        tracing::debug!(
            elapsed = ?started.elapsed(),
            width = rendered.content_width,
            height = rendered.content_height,
            "候选窗位图已画"
        );
        self.swatch = swatch;
        let mut rendered = rendered;
        if let Some(color) = self.swatch {
            tracing::debug!(
                ?color,
                content_x = rendered.content_x,
                content_y = rendered.content_y,
                content_width = rendered.content_width,
                content_height = rendered.content_height,
                pixmap_width = rendered.pixmap.width(),
                pixmap_height = rendered.pixmap.height(),
                scale = rendered.scale,
                "候选窗色块"
            );
            stamp_swatch(&mut rendered, color, self.theme.panel_radius());
        }
        Some(rendered)
    }

    /// 这个主题要不要垫系统材质：亚克力由 DWM 按圆角裁，方角主题（窗口半径为 0）垫上去会被裁圆，
    /// 所以只有圆角主题才垫。
    pub(super) fn material_allowed(&self) -> bool {
        self.theme.window_radius() > 0.5
    }

    /// 候选窗这一帧能不能垫系统材质（[`backdrop::Backdrop::supported`]）。
    pub(super) fn set_material_support(&mut self, supported: bool) {
        self.renderer.set_material_support(supported);
    }

    /// 动画的下一帧；没有在播的返回 `None`。
    pub(super) fn tick(&mut self) -> Option<Rendered> {
        let mut rendered = self
            .renderer
            .tick()
            .inspect_err(|error| tracing::warn!(%error, "候选窗动画帧渲染失败"))
            .ok()
            .flatten()?;
        if let Some(color) = self.swatch {
            stamp_swatch(&mut rendered, color, self.theme.panel_radius());
        }
        Some(rendered)
    }

    /// 当前主题（浅色那一份），键位提示窗口按它画键盘。
    pub(super) fn theme(&self) -> &Theme {
        &self.theme
    }

    /// 候选窗收起：忘掉上一帧，下次显示不从旧位置过渡。
    pub(super) fn forget(&mut self) {
        self.renderer.forget();
    }

    /// 画状态条；`size` 是设置里的大小（百分比）。
    pub(super) fn render_status(
        &mut self,
        cells: &[StatusCell],
        mode: &Mode,
        dark: bool,
        dpi: u32,
        size: u8,
    ) -> Option<RenderedStatus> {
        let scale = scale(dpi) * f32::from(size) / 100.0;
        self.renderer
            .render_status(cells, mode, &self.theme.with_dark(dark), scale)
            .inspect_err(|error| tracing::warn!(%error, "状态条渲染失败"))
            .ok()
    }
}

/// 系统关了「动画效果」（设置 → 辅助功能 → 视觉效果）：不播过渡。读不到当开着。
fn reduce_motion() -> bool {
    let mut enabled = windows::core::BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION 往 pvParam 写一个 BOOL。
    let ok = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            windows::Win32::UI::WindowsAndMessaging::SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut enabled).cast()),
            windows::Win32::UI::WindowsAndMessaging::SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && !enabled.as_bool()
}

/// 点 → 像素的倍数。
fn scale(dpi: u32) -> f32 {
    dpi.max(96) as f32 / 96.0
}

/// 在内容区右上角盖一块方色（`vcol` 的预览）。
///
/// 画在位图上而不是交给渲染器：色块是「这一帧的附加信息」，进不了主题模板，也不该为它改
/// 帧数据的结构（那张结构有一百多处字面量）。位图是预乘 RGBA，这里按不透明度预乘后写进去。
fn stamp_swatch(rendered: &mut Rendered, color: [u8; 4], corner: f32) {
    let scale = rendered.scale.max(0.5);
    let diameter = (14.0 * scale).round().max(8.0) as u32;
    let margin = (7.0 * scale).round().max(3.0) as u32;
    // 形状跟随主题：墨岩的 `panel.radius` 是 0，画方块；圆角够大就是圆点
    let radius = (corner * scale).clamp(0.0, diameter as f32 / 2.0);
    let [r, g, b, a] = color;
    let alpha = f32::from(a) / 255.0;
    let fill = [
        (f32::from(r) * alpha).round() as u8,
        (f32::from(g) * alpha).round() as u8,
        (f32::from(b) * alpha).round() as u8,
        a,
    ];
    // 边：颜色亮就描深边、深就描亮边。深色主题下的深色块（`#123654`）少了这一圈
    // 就跟背景糊在一起，用户会以为没画。
    let luminance = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    let edge = if luminance > 140.0 {
        [0, 0, 0, 96]
    } else {
        [255, 255, 255, 120]
    };
    let width = rendered.pixmap.width();
    let height = rendered.pixmap.height();
    let stride = width as usize * 4;
    let left = rendered
        .content_x
        .saturating_add(rendered.content_width)
        .saturating_sub(diameter + margin);
    let top = rendered.content_y.saturating_add(margin);
    let size = diameter as f32;
    let data = rendered.pixmap.data_mut();
    for y in top..(top + diameter).min(height) {
        for x in left..(left + diameter).min(width) {
            let px = (x - left) as f32 + 0.5;
            let py = (y - top) as f32 + 0.5;
            if !covered(px, py, size, radius) {
                continue;
            }
            // 往里缩一个像素还在形状里，就是内部；否则是描边那一圈
            let pixel = if covered(px - 1.0, py - 1.0, size - 2.0, (radius - 1.0).max(0.0)) {
                fill
            } else {
                edge
            };
            let offset = y as usize * stride + x as usize * 4;
            if let Some(slot) = data.get_mut(offset..offset + 4) {
                slot.copy_from_slice(&pixel);
            }
        }
    }
}

/// 圆角矩形：点落在 `size × size`、四角半径 `radius` 的范围内。
fn covered(x: f32, y: f32, size: f32, radius: f32) -> bool {
    if size <= 0.0 || x < 0.0 || y < 0.0 || x > size || y > size {
        return false;
    }
    if radius <= 0.0 {
        return true;
    }
    let cx = x.clamp(radius, size - radius);
    let cy = y.clamp(radius, size - radius);
    let dx = x - cx;
    let dy = y - cy;
    dx * dx + dy * dy <= radius * radius
}
