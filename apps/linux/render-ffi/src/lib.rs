//! Linux Fcitx 自绘候选窗的窄 C ABI。Engine 与设置读写仍留在各自进程。
mod display;
mod exposure;
mod info;
mod region;
mod result;

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use qingjian_platform::{Appearance, LayoutMode};
use qingjian_render::{FontLibrary, Layout, Rendered, Renderer, Theme, ThemeLibrary, UserFonts};

use crate::exposure::Exposure;
use crate::region::InteractionRegion;
use crate::result::RenderResult;

pub const ABI_VERSION: u32 = 2;
pub const SIZE_ABI_VERSION: u32 = 1;
pub use crate::info::ImageInfo;
const MAX_FRAME_JSON: usize = 1_048_576;

/// 一个字族的名字与它的字体文件。
type FamilyFiles = (String, Vec<PathBuf>);

/// Fcitx 事件线程独占的渲染器与用户主题目录快照。
pub struct QjRenderer {
    renderer: Renderer,

    themes: ThemeLibrary,

    /// 已询问 fontconfig 的主题字族；还在查的先记成空。
    family_files: HashMap<String, Vec<PathBuf>>,

    /// 后台线程查到的字族文件从这里送回。
    found: (Sender<FamilyFiles>, Receiver<FamilyFiles>),

    last_theme_check: Instant,
}

impl QjRenderer {
    fn new() -> Option<Self> {
        let fonts = FontLibrary::system("zh-CN").ok()?;
        let themes_dir = linux_themes_dir();
        let themes = ThemeLibrary::load(themes_dir.as_deref());
        Some(Self {
            renderer: Renderer::new(fonts),
            themes,
            family_files: HashMap::new(),
            found: channel(),
            last_theme_check: Instant::now(),
        })
    }

    /// 收下后台已经查到的字族文件，没问过的字族再起一个线程去查。
    ///
    /// 本函数在 Fcitx 事件线程里跑，不等 `fc-match`：结果没到之前主题按回退字体画，下一帧换上。
    fn refresh_family_files(&mut self, theme: &Theme) {
        for (family, files) in self.found.1.try_iter() {
            self.family_files.insert(family, files);
        }
        for family in theme.font_families() {
            if self.family_files.contains_key(&family) {
                continue;
            }
            self.family_files.insert(family.clone(), Vec::new());
            let sender = self.found.0.clone();
            std::thread::spawn(move || {
                let files = match_family(&family);
                // 渲染器已销毁时没人收，结果作废
                let _ = sender.send((family, files));
            });
        }
    }
}

/// 问 fontconfig 一个字族对应哪些文件，粗体等各档字重都要；`serif` 这类别名没有自己的文件，取 fontconfig 换成的那个。
/// 没装 fontconfig 的命令或查不到就是空。
fn match_family(family: &str) -> Vec<PathBuf> {
    let pattern = escape_family(family);
    let files = font_files("fc-list", &format!(":family={pattern}"));
    if files.is_empty() {
        font_files("fc-match", &pattern)
    } else {
        files
    }
}

fn font_files(program: &str, pattern: &str) -> Vec<PathBuf> {
    let output = Command::new(program)
        .args(["--format=%{file}\\n", pattern])
        .output();
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    // fc-list 的顺序不固定，一个 .ttc 也会按面重复列出
    files.sort();
    files.dedup();
    files
}

/// fontconfig 的模式里 `-`、`:`、`,` 与 `\` 有含义，字族名里带着时要转义。
fn escape_family(family: &str) -> String {
    let mut escaped = String::with_capacity(family.len());
    for ch in family.chars() {
        if matches!(ch, '\\' | '-' | ':' | ',') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn linux_themes_dir() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share"))
        })?;
    Some(data.join("qingjian/custom/themes"))
}

/// # Safety
/// 返回的句柄必须由调用方单线程持有，并由 `qj_renderer_destroy` 释放。
#[unsafe(no_mangle)]
pub extern "C" fn qj_renderer_create(version: u32) -> *mut QjRenderer {
    if version != ABI_VERSION {
        return std::ptr::null_mut();
    }
    catch_unwind(|| {
        QjRenderer::new()
            .map(Box::new)
            .map(Box::into_raw)
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

/// # Safety
/// `handle` 必须来自本库且不得重复释放；null 安全。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_renderer_destroy(handle: *mut QjRenderer) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !handle.is_null() {
            drop(unsafe { Box::from_raw(handle) });
        }
    }));
}

/// 切换私密输入边界时清除文字整形缓存。
/// # Safety
/// `handle` 必须是有效的独占渲染器，或 null。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_renderer_clear_text_cache(handle: *mut QjRenderer) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(renderer) = unsafe { handle.as_mut() } {
            renderer.renderer.clear_text_cache();
        }
    }));
}

/// 由一份 JSON 帧选择主题、构建自绘窗口并返回独立结果句柄。
/// # Safety
/// `handle` 是有效的独占渲染器；`json` 指向 `length` 个可读字节并在调用期间有效。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_renderer_render(
    handle: *mut QjRenderer,
    version: u32,
    json: *const u8,
    length: u64,
    scale: f32,
    max_width: u32,
    max_height: u32,
    dark: u32,
) -> *mut RenderResult {
    unsafe {
        qj_renderer_render_sized(
            handle,
            version,
            SIZE_ABI_VERSION,
            json,
            length,
            scale,
            1.0,
            1.0,
            max_width,
            max_height,
            dark,
        )
    }
}

/// UI 与文字倍率独立应用；保留简单入口的原尺寸语义。
/// # Safety
/// 句柄与 JSON 的有效性要求和 `qj_renderer_render` 相同。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_renderer_render_sized(
    handle: *mut QjRenderer,
    version: u32,
    size_version: u32,
    json: *const u8,
    length: u64,
    raster_scale: f32,
    ui_scale: f32,
    text_scale: f32,
    max_width: u32,
    max_height: u32,
    dark: u32,
) -> *mut RenderResult {
    if handle.is_null()
        || version != ABI_VERSION
        || size_version != SIZE_ABI_VERSION
        || json.is_null()
        || length == 0
        || length > MAX_FRAME_JSON as u64
        || !raster_scale.is_finite()
        || !(0.5..=4.0).contains(&raster_scale)
        || !ui_scale.is_finite()
        || !(0.75..=2.0).contains(&ui_scale)
        || !text_scale.is_finite()
        || !(0.5..=3.0).contains(&text_scale)
        || max_width == 0
        || max_height == 0
        || dark > 1
    {
        return std::ptr::null_mut();
    }

    catch_unwind(AssertUnwindSafe(|| {
        let bytes = unsafe { std::slice::from_raw_parts(json, length as usize) };
        let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        let protocol: qingjian_platform::protocol::Frame =
            serde_json::from_value(value.clone()).ok()?;
        let dark = match protocol.appearance {
            Appearance::Dark => true,
            Appearance::Light => false,
            Appearance::System => dark == 1,
        };
        let renderer = unsafe { &mut *handle };
        if renderer.last_theme_check.elapsed() >= Duration::from_secs(1) {
            renderer.themes.refresh();
            renderer.last_theme_check = Instant::now();
        }
        let display = display::from_protocol(&protocol, &value);
        let style = &display.style;
        let fonts = UserFonts {
            candidate: string(style, "candidate_font"),
            candidate_latin: string(style, "candidate_latin_font"),
            preedit: string(style, "preedit_font"),
            annotation: string(style, "annotation_font"),
            annotation_latin: string(style, "annotation_latin_font"),
            index: string(style, "index_font"),
        };
        let theme = renderer
            .themes
            .resolve(&display.theme_id, dark)
            .with_user_fonts(fonts);
        let candidate_size =
            positive_or_theme_size(&theme, "candidate", number(style, "candidate_size"));
        let annotation_size =
            positive_or_theme_size(&theme, "annotation", number(style, "annotation_size"));
        let optional_size = |key: &str| {
            let size = number(style, key);
            (size.is_finite() && size > 0.0).then_some(size * text_scale)
        };
        let preedit_size = optional_size("preedit_size");
        let index_size = optional_size("index_size");
        let theme = theme
            .with_text_sizes(qingjian_render::TextSizes {
                candidate: Some(candidate_size * text_scale),
                preedit: preedit_size,
                annotation: Some(annotation_size * text_scale),
                index: index_size,
            })
            .with_text_weights(qingjian_render::TextWeights {
                candidate: integer(style, "candidate_weight"),
                preedit: integer(style, "preedit_weight"),
                annotation: integer(style, "annotation_weight"),
                index: integer(style, "index_weight"),
            })
            // 缺省（旧 Server 没带这一项）为 0，Theme 按原尺寸 1.0 处理。
            .with_window_scale(number(style, "window_scale"))
            // 每次提交只画一张位图，没有逐帧重画：过渡要直接落到终点
            .with_animations(false);
        renderer.refresh_family_files(&theme);
        let QjRenderer {
            renderer: engine,
            family_files,
            ..
        } = renderer;
        engine.load_theme_fonts(&theme, |family| {
            family_files.get(family).cloned().unwrap_or_default()
        });
        let layout = match protocol.layout {
            LayoutMode::Vertical => Layout::Vertical,
            LayoutMode::Horizontal => Layout::Horizontal,
        };
        let mut rendered = render_fitting(
            engine,
            &display.frame,
            layout,
            &theme,
            raster_scale * ui_scale,
            (max_width.min(1600), max_height.min(900)),
        )?;
        rendered.hits.retain(|hit| {
            use qingjian_render::HitTarget;
            match hit.target {
                HitTarget::Candidate(row) | HitTarget::Translation { candidate: row, .. } => {
                    display
                        .frame
                        .rows
                        .get(row)
                        .is_some_and(|row| !row.text.is_empty())
                }
                HitTarget::Page(-1 | 1) => true,
                _ => false,
            }
        });
        let exposures = display
            .senses
            .into_iter()
            .filter(|sense| {
                rendered.hits.iter().any(|hit| {
                    matches!(
                        hit.target,
                        qingjian_render::HitTarget::Translation { candidate, sense: index }
                            if candidate == sense.row && index == sense.sense
                    )
                })
            })
            .map(|sense| Exposure {
                row: sense.row,
                sense: sense.sense,
            })
            .collect();
        Some(Box::into_raw(Box::new(RenderResult {
            rendered,
            exposures,
        })))
    }))
    .ok()
    .flatten()
    .unwrap_or_default()
}

fn render_fitting(
    renderer: &mut Renderer,
    frame: &qingjian_render::Frame,
    layout: Layout,
    theme: &Theme,
    mut scale: f32,
    (max_width, max_height): (u32, u32),
) -> Option<Rendered> {
    let mut rendered = renderer.render(frame, layout, theme, scale).ok()?;
    let minimum_scale = scale.min(0.5);
    for _ in 0..2 {
        let width = rendered.pixmap.width();
        let height = rendered.pixmap.height();
        if width <= max_width && height <= max_height {
            return Some(rendered);
        }
        // 用同一倍率重新排版，保留全部候选与命中区；留两像素给字形和装饰的取整。
        let ratio = (max_width.saturating_sub(2) as f32 / width as f32)
            .min(max_height.saturating_sub(2) as f32 / height as f32);
        scale *= ratio;
        if scale < minimum_scale {
            return None;
        }
        rendered = renderer.render(frame, layout, theme, scale).ok()?;
    }
    (rendered.pixmap.width() <= max_width && rendered.pixmap.height() <= max_height)
        .then_some(rendered)
}

fn string(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn number(value: &serde_json::Value, key: &str) -> f32 {
    value
        .get(key)
        .and_then(serde_json::Value::as_f64)
        .map(|number| number as f32)
        .unwrap_or_default()
}

fn positive_or_theme_size(theme: &qingjian_render::Theme, name: &str, configured: f32) -> f32 {
    if configured.is_finite() && configured > 0.0 {
        configured
    } else {
        theme.theme_size(name).unwrap_or(16.0)
    }
}

fn integer(value: &serde_json::Value, key: &str) -> Option<u16> {
    value
        .get(key)
        .and_then(serde_json::Value::as_u64)
        .and_then(|number| u16::try_from(number).ok())
}

/// 返回 RGBA 位图的只读信息，像素借用到结果释放为止。
/// # Safety
/// `result`、`out` 必须有效，允许任一为空并返回 false。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_result_image(result: *const RenderResult, out: *mut ImageInfo) -> bool {
    if result.is_null() || out.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let result = unsafe { &*result };
        let pixmap = &result.rendered.pixmap;
        unsafe {
            *out = ImageInfo {
                width: pixmap.width(),
                height: pixmap.height(),
                content_x: result.rendered.content_x,
                content_y: result.rendered.content_y,
                content_width: result.rendered.content_width,
                content_height: result.rendered.content_height,
                stride: pixmap.width() * 4,
                length: pixmap.data().len() as u64,
                pixels: pixmap.data().as_ptr(),
                truncated: 0,
                layout_ns: 0,
                raster_ns: 0,
            };
        }
        true
    }))
    .unwrap_or(false)
}

/// 命中候选返回槽位；未命中候选时返回 -1，翻页另用 qj_result_page。
/// # Safety
/// `result` 是有效结果或 null。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_result_hit(result: *const RenderResult, x: u32, y: u32) -> i32 {
    if result.is_null() {
        return -1;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let result = unsafe { &*result };
        let x = x as f32 - result.rendered.content_x as f32;
        let y = y as f32 - result.rendered.content_y as f32;
        match result
            .rendered
            .hit_at(x / result.rendered.scale, y / result.rendered.scale)
        {
            Some(qingjian_render::HitTarget::Candidate(index)) => index as i32,
            Some(qingjian_render::HitTarget::Translation { candidate, .. }) => candidate as i32,
            _ => -1,
        }
    }))
    .unwrap_or(-1)
}

/// 返回上一页 -1、下一页 1、未命中 0。
/// # Safety
/// `result` 是有效结果或 null。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_result_page(result: *const RenderResult, x: u32, y: u32) -> i32 {
    if result.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let result = unsafe { &*result };
        let x = (x as f32 - result.rendered.content_x as f32) / result.rendered.scale;
        let y = (y as f32 - result.rendered.content_y as f32) / result.rendered.scale;
        match result.rendered.hit_at(x, y) {
            Some(qingjian_render::HitTarget::Page(direction)) => direction as i32,
            _ => 0,
        }
    }))
    .unwrap_or(0)
}

/// 返回点击区域供 GNOME Shell 建立候选命中区。
/// # Safety
/// `result` 是有效结果，`out` 指向可写项，允许为空并返回 false。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_result_region(
    result: *const RenderResult,
    index: u32,
    out: *mut InteractionRegion,
) -> bool {
    if result.is_null() || out.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let result = unsafe { &*result };
        let rendered = &result.rendered;
        let Some((hit, x, y, width, height)) = rendered
            .hits
            .iter()
            .filter_map(|hit| {
                let left = hit.x + rendered.content_x as f32;
                let top = hit.y + rendered.content_y as f32;
                let x = left.max(0.0);
                let y = top.max(0.0);
                let width = (left + hit.width).min(rendered.pixmap.width() as f32) - x;
                let height = (top + hit.height).min(rendered.pixmap.height() as f32) - y;
                (width > 0.0 && height > 0.0).then_some((hit, x, y, width, height))
            })
            .nth(index as usize)
        else {
            return false;
        };
        let action = match hit.target {
            qingjian_render::HitTarget::Candidate(index)
            | qingjian_render::HitTarget::Translation {
                candidate: index, ..
            } => i32::try_from(index).unwrap_or(-3),
            qingjian_render::HitTarget::Page(-1) => -1,
            qingjian_render::HitTarget::Page(1) => -2,
            _ => -3,
        };
        unsafe {
            *out = InteractionRegion {
                x,
                y,
                width,
                height,
                action,
            };
        }
        true
    }))
    .unwrap_or(false)
}

/// 顺序读取完整呈现的译词义项。
/// # Safety
/// `result` 是有效结果，`row` 与 `sense` 指向可写值。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_result_exposure(
    result: *const RenderResult,
    index: u32,
    row: *mut u32,
    sense: *mut u32,
) -> bool {
    if result.is_null() || row.is_null() || sense.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let result = unsafe { &*result };
        let Some(exposure) = result.exposures.get(index as usize) else {
            return false;
        };
        unsafe {
            *row = exposure.row as u32;
            *sense = exposure.sense as u32;
        }
        true
    }))
    .unwrap_or(false)
}

/// 释放结果与其像素存储。
/// # Safety
/// `result` 必须来自本库且不得重复释放；null 安全。
#[unsafe(no_mangle)]
pub unsafe extern "C" fn qj_result_destroy(result: *mut RenderResult) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !result.is_null() {
            drop(unsafe { Box::from_raw(result) });
        }
    }));
}

/// ABI 的结构版本。
#[unsafe(no_mangle)]
pub extern "C" fn qj_render_abi_version() -> u32 {
    ABI_VERSION
}

#[cfg(test)]
mod tests {
    use super::escape_family;

    #[test]
    fn family_names_are_escaped_for_fontconfig_patterns() {
        assert_eq!(escape_family("Noto Sans CJK SC"), "Noto Sans CJK SC");
        assert_eq!(escape_family("Foo-Bar: A, B"), r"Foo\-Bar\: A\, B");
    }
}
