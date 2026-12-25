//! 主题的图片与字体素材：加载主题时读进来，图片解码一次、渲染时按路径取；字体只核对路径，由渲染器加载。
//! 用户主题从主题目录读；内置主题的图片编进程序（`include_bytes!`），按同样的路径查表，不带字体（只用系统字体）。
//!
//! 路径相对 `theme.json`，不能是绝对路径、不能含 `..`（主题不能读主题目录以外的文件）；图片按扩展名认 PNG、JPG（`.jpg` /
//! `.jpeg`）、WebP（文件上限 [`MAX_RASTER_BYTES`]、边长上限 [`MAX_SIDE`]）与 SVG（文件上限 [`MAX_SVG_BYTES`]、原始尺寸
//! 不超过 [`MAX_SIDE`]），别的扩展名按 PNG 读；字体单个文件上限 [`MAX_FONT_BYTES`]。读不进来的记警告，用到图片的填充不画，
//! 用到字体的样式按回退链往后找。

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Cursor;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use bamboo_slip::SvgImage;
use bamboo_slip::tiny_skia::{IntSize, Pixmap};
use image_webp::WebPDecoder;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

use super::file::ThemeFile;
use super::file::node::{NodeKind, NodeSpec};

/// 图片边长上限（像素）。
const MAX_SIDE: u32 = 4096;

/// 单个 PNG / JPG / WebP 文件上限（字节），与字体一样。读文件时按它挡，超大的文件不整份读进内存；
/// JPG 与 WebP 读完文件头就查 [`MAX_SIDE`]，PNG 要等解码后才查得到。
const MAX_RASTER_BYTES: u64 = 32 * 1024 * 1024;

/// 单个 SVG 文件上限（字节）。
const MAX_SVG_BYTES: u64 = 4 * 1024 * 1024;

/// 随主题带的单个字体文件上限（字节）：裁过字的中文字体在 10 MB 以内，整个主题包上限 32 MB。
const MAX_FONT_BYTES: u64 = 32 * 1024 * 1024;

#[derive(Debug, Default)]
pub(crate) struct Assets {
    /// 主题里写的路径 → 解码好的预乘位图。
    images: HashMap<String, Arc<Pixmap>>,

    /// 主题里写的路径 → 解析好的 SVG。
    svgs: HashMap<String, Arc<SvgImage>>,

    /// 随主题带的字体文件。
    fonts: Vec<PathBuf>,
}

impl Assets {
    /// 读 `file` 里用到的全部图片与字体；`dir` 是主题目录。`inherited` 是所继承内置主题编进程序的图片：
    /// 主题目录里没有的图片到那里找，`extends` 樱花这类带图的内置主题、只改颜色字号时不用把图拷一份。
    pub(crate) fn load(file: &ThemeFile, dir: &Path, inherited: &[(&str, &'static [u8])]) -> Self {
        let mut assets = Self::decode(file, |path, limit| match read_file(dir, path, limit) {
            Err(MISSING) => find_embedded(inherited, path),
            read => read,
        });
        for font in &file.fonts {
            match font_path(dir, &font.file) {
                Ok(path) if !assets.fonts.contains(&path) => assets.fonts.push(path),
                Ok(_) => {}
                Err(problem) => {
                    tracing::warn!(
                        id = file.meta.id,
                        path = font.file,
                        problem,
                        "theme font skipped"
                    );
                }
            }
        }
        assets
    }

    /// 内置主题：图片从编进程序的文件表（路径 → 内容）里取。
    pub(crate) fn embedded(file: &ThemeFile, files: &[(&str, &'static [u8])]) -> Self {
        Self::decode(file, |path, _| find_embedded(files, path))
    }

    /// 解码节点树里用到的全部图片；`read` 按路径给文件内容，第二个参数是这种图片的字节上限。
    fn decode<'a>(
        file: &ThemeFile,
        read: impl Fn(&str, u64) -> Result<Cow<'a, [u8]>, &'static str>,
    ) -> Self {
        let mut images = HashMap::new();
        let mut svgs = HashMap::new();
        for path in image_paths(file) {
            if images.contains_key(&path) || svgs.contains_key(&path) {
                continue;
            }
            let loaded = if is_svg(&path) {
                read(&path, MAX_SVG_BYTES)
                    .and_then(|data| decode_svg(&data))
                    .map(|svg| {
                        svgs.insert(path.clone(), Arc::new(svg));
                    })
            } else {
                read(&path, MAX_RASTER_BYTES)
                    .and_then(|data| decode_raster(&path, &data))
                    .map(|image| {
                        images.insert(path.clone(), Arc::new(image));
                    })
            };
            if let Err(problem) = loaded {
                tracing::warn!(id = file.meta.id, path, problem, "theme image skipped");
            }
        }
        Self {
            images,
            svgs,
            fonts: Vec::new(),
        }
    }

    pub(crate) fn image(&self, path: &str) -> Option<Arc<Pixmap>> {
        self.images.get(path).cloned()
    }

    pub(crate) fn svg(&self, path: &str) -> Option<Arc<SvgImage>> {
        self.svgs.get(path).cloned()
    }

    pub(crate) fn fonts(&self) -> &[PathBuf] {
        &self.fonts
    }
}

/// 主题里写的相对路径 → 主题目录里的路径；绝对路径与 `..` 拒掉。
fn inside(dir: &Path, path: &str) -> Result<PathBuf, &'static str> {
    let relative = Path::new(path);
    if !relative
        .components()
        .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
    {
        return Err("outside the theme directory");
    }
    Ok(dir.join(relative))
}

fn font_path(dir: &Path, path: &str) -> Result<PathBuf, &'static str> {
    let path = inside(dir, path)?;
    let size = std::fs::metadata(&path).map_err(|_| "not found")?.len();
    if size > MAX_FONT_BYTES {
        return Err("too large");
    }
    Ok(path)
}

fn is_svg(path: &str) -> bool {
    has_extension(path, &["svg"])
}

fn has_extension(path: &str, names: &[&str]) -> bool {
    Path::new(path).extension().is_some_and(|extension| {
        names
            .iter()
            .any(|name| extension.eq_ignore_ascii_case(name))
    })
}

/// 文件不存在时的问题描述（目录里没有就去继承的内置主题里找）。
const MISSING: &str = "not found";

fn find_embedded(
    files: &[(&str, &'static [u8])],
    path: &str,
) -> Result<Cow<'static, [u8]>, &'static str> {
    files
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(_, data)| Cow::Borrowed(*data))
        .ok_or(MISSING)
}

/// 主题目录里的文件，超过 `limit` 字节的不读。
fn read_file(dir: &Path, path: &str, limit: u64) -> Result<Cow<'static, [u8]>, &'static str> {
    let path = inside(dir, path)?;
    if std::fs::metadata(&path).map_err(|_| MISSING)?.len() > limit {
        return Err("too large");
    }
    std::fs::read(&path)
        .map(Cow::Owned)
        .map_err(|_| "unreadable")
}

fn decode_svg(data: &[u8]) -> Result<SvgImage, &'static str> {
    let svg = SvgImage::parse(data).map_err(|_| "not a valid SVG")?;
    let (width, height) = svg.size();
    if width > MAX_SIDE as f32 || height > MAX_SIDE as f32 {
        return Err("too large");
    }
    Ok(svg)
}

/// 按扩展名把一张 PNG / JPG / WebP 解成预乘位图，边长上限 4096；错误是给日志的英文原因。
pub fn decode_raster(path: &str, data: &[u8]) -> Result<Pixmap, &'static str> {
    if has_extension(path, &["jpg", "jpeg"]) {
        decode_jpeg(data)
    } else if has_extension(path, &["webp"]) {
        decode_webp(data)
    } else {
        decode_png(data)
    }
}

fn decode_png(data: &[u8]) -> Result<Pixmap, &'static str> {
    let image = Pixmap::decode_png(data).map_err(|_| "not a valid PNG")?;
    if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
        return Err("too large");
    }
    Ok(image)
}

fn decode_jpeg(data: &[u8]) -> Result<Pixmap, &'static str> {
    let side = MAX_SIDE as usize;
    let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
    let mut decoder = JpegDecoder::new_with_options(Cursor::new(data), options);
    decoder.decode_headers().map_err(|_| "not a valid JPG")?;
    let (width, height) = decoder.dimensions().ok_or("not a valid JPG")?;
    if width > side || height > side {
        return Err("too large");
    }
    // JPG 没有透明度，RGBA 输出的 alpha 全是 255，不用再预乘。
    let pixels = decoder.decode().map_err(|_| "not a valid JPG")?;
    pixmap(pixels, width as u32, height as u32)
}

fn decode_webp(data: &[u8]) -> Result<Pixmap, &'static str> {
    let mut decoder = WebPDecoder::new(Cursor::new(data)).map_err(|_| "not a valid WebP")?;
    let (width, height) = decoder.dimensions();
    if width > MAX_SIDE || height > MAX_SIDE {
        return Err("too large");
    }
    let size = decoder.output_buffer_size().ok_or("too large")?;
    let mut pixels = vec![0; size];
    decoder
        .read_image(&mut pixels)
        .map_err(|_| "not a valid WebP")?;
    let pixels = if decoder.has_alpha() {
        for pixel in pixels.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
        pixels
    } else {
        pixels
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[red, green, blue]| [red, green, blue, 255])
            .collect()
    };
    pixmap(pixels, width, height)
}

/// 预乘好的 RGBA 字节 → 位图。
fn pixmap(pixels: Vec<u8>, width: u32, height: u32) -> Result<Pixmap, &'static str> {
    let size = IntSize::from_wh(width, height).ok_or("empty image")?;
    Pixmap::from_vec(pixels, size).ok_or("not a valid image")
}

/// 主题里写到的全部图片路径（可能重复）。
pub(super) fn image_paths(file: &ThemeFile) -> Vec<String> {
    let mut paths = Vec::new();
    for component in file.components.values() {
        collect(component, &mut paths);
    }
    collect(&file.windows.vertical, &mut paths);
    collect(&file.windows.horizontal, &mut paths);
    if let Some(root) = &file.status_bar.root {
        collect(root, &mut paths);
    }
    let decorations = file.panel.decorations.nodes();
    for node in decorations.chain(file.keyboard.decorations.nodes()) {
        collect(node, &mut paths);
    }
    let panel = &file.panel;
    let keyboard = &file.keyboard;
    let fills = [
        &panel.background,
        &panel.pill_fill,
        &panel.highlight,
        &keyboard.background,
        &keyboard.key_fill,
        &keyboard.pressed_fill,
        &keyboard.next_fill,
    ];
    let fills = fills.into_iter().chain(&keyboard.dimmed_fill);
    for fill in fills {
        paths.extend(fill.images().into_iter().map(str::to_owned));
    }
    paths
}

/// 收集节点树里的图片路径。
fn collect(node: &NodeSpec, out: &mut Vec<String>) {
    if let NodeKind::Frame { fill, children, .. } = &node.kind {
        if let Some(fill) = fill {
            out.extend(fill.images().into_iter().map(str::to_owned));
        }
        for child in children {
            collect(child, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Assets, MAX_RASTER_BYTES, MAX_SVG_BYTES, decode_raster, read_file};
    use crate::theme::Theme;

    const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"/>"#;

    #[test]
    fn embedded_files_are_found_by_theme_path() {
        let theme = Theme::from_json(
            r#"{ "extends": "qingjian", "schema": 1, "meta": { "id": "e", "name": "e" },
                 "windows": { "vertical": { "fill": { "image": "images/a.svg" } },
                              "horizontal": { "fill": { "image": "images/missing.png" } } } }"#,
            false,
        )
        .unwrap();
        let assets = Assets::embedded(theme.file(), &[("images/a.svg", SVG)]);
        assert!(assets.svg("images/a.svg").is_some());
        assert!(assets.image("images/missing.png").is_none());
        assert!(assets.fonts().is_empty());
    }

    /// PNG 与 SVG 一样按文件大小限量读入。
    #[test]
    fn png_is_read_with_a_byte_limit() {
        let theme = Theme::from_json(
            r#"{ "extends": "qingjian", "schema": 1, "meta": { "id": "l", "name": "l" },
                 "windows": { "vertical": { "fill": { "image": "images/a.png" } },
                              "horizontal": { "fill": { "image": "images/b.svg" } } } }"#,
            false,
        )
        .unwrap();
        let limits = std::cell::RefCell::new(Vec::new());
        let assets = Assets::decode(theme.file(), |path, limit| {
            limits.borrow_mut().push((path.to_owned(), limit));
            Err("not found")
        });
        let limits = limits.into_inner();
        let png = limits
            .iter()
            .find(|(path, _)| path == "images/a.png")
            .map(|(_, limit)| *limit);
        assert_eq!(
            png,
            Some(MAX_RASTER_BYTES),
            "PNG 要按 {MAX_RASTER_BYTES} 字节限量"
        );
        let svg = limits
            .iter()
            .find(|(path, _)| path == "images/b.svg")
            .map(|(_, limit)| *limit);
        assert_eq!(svg, Some(MAX_SVG_BYTES));
        assert!(assets.image("images/a.png").is_none());
    }

    /// 超过上限的 PNG 连读都不读，直接记「太大」。
    #[test]
    fn an_oversized_png_file_is_refused_before_being_read() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-theme-limit-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = std::fs::File::create(dir.join("big.png")).unwrap();
        file.set_len(MAX_RASTER_BYTES + 1).unwrap();
        drop(file);
        assert!(matches!(
            read_file(&dir, "big.png", MAX_RASTER_BYTES),
            Err("too large")
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn rgba(image: &bamboo_slip::Pixmap, x: u32, y: u32) -> [u8; 4] {
        let pixel = image.pixel(x, y).unwrap().demultiply();
        [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()]
    }

    /// JPG 按扩展名认（大小写都行），解出来不透明。
    #[test]
    fn jpg_decodes_opaque() {
        let data = include_bytes!("../../tests/fixtures/images/red.jpg");
        let image = decode_raster("images/a.JPEG", data).unwrap();
        assert_eq!((image.width(), image.height()), (2, 2));
        let [red, green, blue, alpha] = rgba(&image, 1, 1);
        assert!(red > 240 && green < 16 && blue < 16, "{red} {green} {blue}");
        assert_eq!(alpha, 255);
    }

    /// WebP 带透明度的按预乘存进位图，取出来还原成原来的颜色；不带透明度的补成不透明。
    #[test]
    fn webp_keeps_alpha() {
        let data = include_bytes!("../../tests/fixtures/images/alpha.webp");
        let image = decode_raster("images/a.webp", data).unwrap();
        assert_eq!((image.width(), image.height()), (2, 2));
        let top = rgba(&image, 0, 0);
        assert_eq!(top[3], 128);
        assert!(top[2] >= 250 && top[0] == 0, "{top:?}");
        assert_eq!(rgba(&image, 1, 1), [255, 0, 0, 255]);

        let data = include_bytes!("../../tests/fixtures/images/opaque.webp");
        let image = decode_raster("images/b.webp", data).unwrap();
        assert_eq!(rgba(&image, 0, 0), [0, 255, 0, 255]);
    }

    /// 扩展名和内容对不上的读不进来，不会当成别的格式乱画。
    #[test]
    fn mismatched_extension_is_refused() {
        let data = include_bytes!("../../tests/fixtures/images/red.jpg");
        assert!(decode_raster("images/a.webp", data).is_err());
        assert!(decode_raster("images/a.png", data).is_err());
    }
}
