//! 文字测绘：cosmic-text 整形 + swash 栅格，单行、像素坐标；普通字形走覆盖率遮罩，彩色 emoji 走 RGBA 位图。

#[cfg(not(target_os = "ios"))]
mod colrv1;
#[cfg(any(target_os = "ios", target_os = "macos"))]
mod coretext;
mod decoration;
#[cfg(not(target_os = "ios"))]
mod fallback;
pub mod font;
#[cfg(not(target_os = "ios"))]
mod latin;
mod locale;
#[cfg(not(target_os = "ios"))]
mod measure_key;
mod quotes;
mod resolved_family;
#[cfg(not(target_os = "ios"))]
mod shaped;
mod size;
mod style;

mod metrics;
mod paint;

#[cfg(not(target_os = "ios"))]
use std::collections::HashMap;
use std::collections::HashSet;
#[cfg(not(target_os = "ios"))]
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;

#[cfg(not(target_os = "ios"))]
use cosmic_text::fontdb::ID;
#[cfg(not(target_os = "ios"))]
use cosmic_text::{Buffer, FontSystem, Metrics, SwashCache};

use crate::canvas::Canvas;
#[cfg(not(target_os = "ios"))]
use crate::color::Color;
use crate::fonts::FontLibrary;
#[cfg(not(target_os = "ios"))]
use crate::fonts::{Trak, WeightAliases, drawable};

pub use decoration::Decoration;
pub use size::TextSize;
pub use style::TextStyle;

use font::{FamilyList, FamilyTable};
#[cfg(not(target_os = "ios"))]
use measure_key::MeasureKey;
use resolved_family::ResolvedFamily;
#[cfg(not(target_os = "ios"))]
use shaped::ShapedText;

/// 整形缓存的上限，满了整个清掉（移动端收敛到 1024 控制 Native Heap，桌面保持 4096）。
#[cfg(all(not(target_os = "ios"), target_os = "android"))]
const MEASURED_LIMIT: usize = 1024;

#[cfg(all(not(target_os = "ios"), not(target_os = "android")))]
const MEASURED_LIMIT: usize = 4096;

/// COLRv1 彩色位图缓存上限（每张 ~36KB，移动端 256 条 ≤ 9MB，足够覆盖 8+ 屏表情无抖动）。
#[cfg(all(not(target_os = "ios"), target_os = "android"))]
const COLR_CACHE_LIMIT: usize = 256;

#[cfg(all(not(target_os = "ios"), not(target_os = "android")))]
const COLR_CACHE_LIMIT: usize = 1024;

/// `SwashCache` 灰度字形掩码缓存上限，防止长时间连续输入下无界增长。
#[cfg(all(not(target_os = "ios"), target_os = "android"))]
const SWASH_CACHE_LIMIT: usize = 1024;

#[cfg(all(not(target_os = "ios"), not(target_os = "android")))]
const SWASH_CACHE_LIMIT: usize = 4096;

/// 截短文字时补在末尾的省略号。
const ELLIPSIS: &str = "…";

pub(super) fn draw_decoration(
    canvas: &mut Canvas,
    style: &TextStyle,
    x: f32,
    last_line: Option<(f32, f32)>,
) {
    if let (Some(decoration), Some((baseline, line_width))) = (style.decoration, last_line) {
        canvas.fill_rect(
            x,
            baseline + style.size * decoration.offset(),
            line_width,
            Decoration::thickness(style.size),
            style.color,
        );
    }
}

/// 文件能解析、有 swash 能画的轮廓（见 [`drawable`]）就加载进字体库；返回是否加载了。
#[cfg(not(target_os = "ios"))]
fn load_font(font_system: &mut FontSystem, path: &Path) -> bool {
    if !drawable(path) {
        tracing::warn!(path = %path.display(), "font file missing, unreadable or has no drawable outlines; skipped");
        return false;
    }
    match font_system.db_mut().load_font_file(path) {
        Ok(()) => {
            tracing::debug!(path = %path.display(), "font file loaded");
            true
        }
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "failed to load font file");
            false
        }
    }
}

/// 某张字体在这个字号下每个字形要加的间距（像素）；第一次用到时解析它的 `trak` 表。
/// 折行的段落不加：cosmic-text 折行时不知道这份间距，加了会超出折行宽度。
#[cfg(not(target_os = "ios"))]
fn tracking_px(
    font_system: &FontSystem,
    cache: &mut HashMap<ID, Option<Trak>>,
    font_id: ID,
    style: &TextStyle,
) -> f32 {
    if style.wrap {
        return 0.0;
    }
    let trak = cache.entry(font_id).or_insert_with(|| {
        font_system
            .db()
            .with_face_data(font_id, Trak::parse)
            .flatten()
    });
    trak.as_ref()
        .map_or(0.0, |trak| trak.tracking_em(style.points) * style.size)
}

#[cfg(not(target_os = "ios"))]
type ColrKey = (ID, u16, u32, [u8; 4]);

#[cfg(not(target_os = "ios"))]
fn is_colr_font(font_system: &FontSystem, cache: &mut HashMap<ID, bool>, font_id: ID) -> bool {
    if let Some(&has) = cache.get(&font_id) {
        return has;
    }
    let has = font_system
        .db()
        .with_face_data(font_id, |data, index| {
            skrifa::FontRef::from_index(data, index)
                .ok()
                .and_then(|f| skrifa::raw::TableProvider::colr(&f).ok())
                .is_some()
        })
        .unwrap_or(false);
    cache.insert(font_id, has);
    has
}

#[cfg(not(target_os = "ios"))]
fn colr_bitmap(
    font_system: &FontSystem,
    palettes: &mut HashMap<ID, Arc<Vec<tiny_skia::Color>>>,
    cache: &mut HashMap<ColrKey, Option<colrv1::ColrBitmap>>,
    key: cosmic_text::CacheKey,
    foreground: Color,
) -> Option<colrv1::ColrBitmap> {
    let cache_key = (
        key.font_id,
        key.glyph_id,
        key.font_size_bits,
        [foreground.r, foreground.g, foreground.b, foreground.a],
    );
    if let Some(hit) = cache.get(&cache_key) {
        return hit.clone();
    }
    if cache.len() >= COLR_CACHE_LIMIT {
        cache.clear();
    }
    let palette = palettes
        .entry(key.font_id)
        .or_insert_with(|| {
            let parsed = font_system
                .db()
                .with_face_data(key.font_id, colrv1::parse_palette)
                .unwrap_or_default();
            Arc::new(parsed)
        })
        .clone();
    let size_px = f32::from_bits(key.font_size_bits);
    let rendered = font_system
        .db()
        .with_face_data(key.font_id, |data, index| {
            colrv1::rasterize(data, index, key.glyph_id, size_px, foreground, &palette)
        })
        .flatten();
    cache.insert(cache_key, rendered.clone());
    rendered
}

pub struct TextPainter {
    /// 字体库与回退链。
    #[cfg(not(target_os = "ios"))]
    font_system: FontSystem,

    /// 字形位图缓存（按字体、字号、亚像素位移）。
    #[cfg(not(target_os = "ios"))]
    cache: SwashCache,

    /// 复用的单行缓冲。
    #[cfg(not(target_os = "ios"))]
    buffer: Buffer,

    /// 每张字体的字距表（没有的记 `None`），按字形所用字体各查各的，与 CoreText 一致。
    #[cfg(not(target_os = "ios"))]
    tracking: HashMap<ID, Option<Trak>>,

    /// 覆盖率 gamma 查找表，按 gamma 值缓存。
    #[cfg(not(target_os = "ios"))]
    gamma_tables: HashMap<u32, Box<[u8; 256]>>,

    /// 当前的字族表；换了表或加载了新字体就重新挑。
    families: Option<Arc<FamilyTable>>,

    /// 字族表每条回退链挑中的字族名（字体库里的写法）。
    resolved: Vec<ResolvedFamily>,

    /// 要求加载过的字体文件（加载失败的也记，不反复试）。
    loaded: HashSet<PathBuf>,

    /// 整形缓存：外层按样式与折行宽、内层按文字，排版量宽与绘制共用同一遍整形。字体、字族、光学字号变了就清。
    #[cfg(not(target_os = "ios"))]
    shaped: HashMap<MeasureKey, HashMap<String, Arc<ShapedText>>>,

    /// [`Self::shaped`] 里的总条目数，满 [`MEASURED_LIMIT`] 时整表清掉。
    #[cfg(not(target_os = "ios"))]
    shaped_count: usize,

    /// 给字族补的缺档字重，加载了新字体就重补。
    #[cfg(not(target_os = "ios"))]
    weight_aliases: WeightAliases,

    /// 系统字体（各地区版本都在），换 locale 时从它重建 [`Self::font_system`]。
    #[cfg(not(target_os = "ios"))]
    library: FontLibrary,

    /// 当前的 locale，决定汉字用哪个地区的字形。
    locale: String,

    /// 光学字号（点），换 locale 重建字体系统后要重新设上。
    #[cfg(not(target_os = "ios"))]
    optical_size: Option<f32>,

    /// 哪些字体带 COLR 表（按 `fontdb::ID` 缓存，普通文本字体 O(1) 跳过）。
    #[cfg(not(target_os = "ios"))]
    colr_fonts: HashMap<ID, bool>,

    /// COLR 字体已解析的 CPAL 调色板缓存（按 `fontdb::ID` 缓存，避免每个字形重解析）。
    #[cfg(not(target_os = "ios"))]
    colr_palettes: HashMap<ID, Arc<Vec<tiny_skia::Color>>>,

    /// COLRv1 彩色字形位图缓存（键：字体、字形 ID、字号位、前景色）。
    #[cfg(not(target_os = "ios"))]
    colr_cache: HashMap<ColrKey, Option<colrv1::ColrBitmap>>,

    /// 缺字时已向系统回退链查过的字符（正负缓存：系统也没有的字不再重复查）。
    #[cfg(not(target_os = "ios"))]
    fallback_checked: HashSet<char>,

    /// macOS 缺字按需回退与 `hvgl` 栅格兜底（懒初始化，正常字零开销）。
    #[cfg(target_os = "macos")]
    coretext_fallback: Option<coretext::CoreTextBackend>,

    /// macOS 上 CoreText 能画、但 `swash` 画不出来（如 `PingFangUI.ttc` 私有 `hvgl` 轮廓）的字符集合。
    #[cfg(target_os = "macos")]
    coretext_fallback_chars: HashSet<char>,

    /// iOS 上由系统 CoreText 负责测绘与栅格化（支持 hvgl 苹方与 emjc Emoji，不加载系统 TTC）。
    #[cfg(target_os = "ios")]
    coretext: coretext::CoreTextBackend,
}

impl TextPainter {
    pub fn new(library: FontLibrary) -> Self {
        let locale = library.locale().to_owned();
        #[cfg(target_os = "ios")]
        {
            let _ = library;
            let coretext = coretext::CoreTextBackend::new(&locale);
            Self {
                families: None,
                resolved: Vec::new(),
                loaded: HashSet::new(),
                locale,
                coretext,
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            let mut font_system = library.font_system(&locale);
            let mut weight_aliases = WeightAliases::default();
            weight_aliases.refresh(font_system.db_mut());
            let buffer = Buffer::new(&mut font_system, Metrics::new(16.0, 19.0));
            Self {
                font_system,
                cache: SwashCache::new(),
                buffer,
                tracking: HashMap::new(),
                gamma_tables: HashMap::new(),
                families: None,
                resolved: Vec::new(),
                loaded: HashSet::new(),
                shaped: HashMap::new(),
                shaped_count: 0,
                weight_aliases,
                library,
                locale,
                optical_size: None,
                colr_fonts: HashMap::new(),
                colr_palettes: HashMap::new(),
                colr_cache: HashMap::new(),
                fallback_checked: HashSet::new(),
                #[cfg(target_os = "macos")]
                coretext_fallback: None,
                #[cfg(target_os = "macos")]
                coretext_fallback_chars: HashSet::new(),
            }
        }
    }

    /// 内存吃紧时清空可重建的整形与字形缓存（移动端 `didReceiveMemoryWarning` / `onTrimMemory` 用）。
    pub fn clear_caches(&mut self) {
        self.clear_shaped();
        #[cfg(not(target_os = "ios"))]
        {
            self.cache = SwashCache::new();
        }
        #[cfg(target_os = "macos")]
        if let Some(ct) = &mut self.coretext_fallback {
            ct.clear_caches();
        }
        #[cfg(target_os = "ios")]
        self.coretext.clear_caches();
    }

    fn clear_shaped(&mut self) {
        #[cfg(not(target_os = "ios"))]
        {
            self.shaped.clear();
            self.shaped_count = 0;
            self.colr_fonts.clear();
            self.colr_palettes.clear();
            self.colr_cache.clear();
        }
        #[cfg(target_os = "ios")]
        self.coretext.clear_caches();
    }

    /// 字体库里有没有这个字族（不分大小写）。
    pub fn has_family(&self, name: &str) -> bool {
        self.family_name(name).is_some()
    }

    /// 字体库里这个字族的写法。
    fn family_name(&self, name: &str) -> Option<String> {
        #[cfg(target_os = "ios")]
        {
            self.coretext.has_family(name).then(|| name.to_owned())
        }
        #[cfg(not(target_os = "ios"))]
        {
            self.font_system.db().faces().find_map(|face| {
                face.families
                    .iter()
                    .find(|(family, _)| family.eq_ignore_ascii_case(name))
                    .map(|(family, _)| family.clone())
            })
        }
    }

    #[cfg(any(target_os = "ios", target_os = "macos", target_os = "windows"))]
    fn resolved_family(&self, style: &TextStyle) -> Option<&str> {
        self.resolved
            .get(usize::from(style.family.0))
            .and_then(|entry| entry.main.as_deref())
    }

    /// 加载字体文件；每个文件只试一次。加载了新文件就重新挑字族。
    pub fn load_fonts(&mut self, paths: &[PathBuf]) {
        let mut added = false;
        for path in paths {
            if !self.loaded.insert(path.clone()) {
                continue;
            }
            #[cfg(target_os = "ios")]
            {
                added |= self.coretext.register_font_file(path);
            }
            #[cfg(not(target_os = "ios"))]
            {
                added |= load_font(&mut self.font_system, path);
            }
        }
        if added {
            #[cfg(not(target_os = "ios"))]
            {
                self.weight_aliases.refresh(self.font_system.db_mut());
                self.fallback_checked.clear();
            }
            #[cfg(target_os = "macos")]
            {
                self.coretext_fallback_chars.clear();
                if let Some(ct) = &mut self.coretext_fallback {
                    ct.clear_caches();
                }
            }
            self.families = None;
            self.clear_shaped();
        }
    }

    /// 换成这张字族表：每条回退链挑第一个字体库里有的字族，同一张表不重挑。
    pub fn use_families(&mut self, families: &Arc<FamilyTable>) {
        if self
            .families
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, families))
        {
            return;
        }
        self.resolved = families
            .chains()
            .iter()
            .map(|chain| ResolvedFamily {
                main: self.first_installed(&chain.main),
                latin: chain
                    .latin
                    .as_ref()
                    .and_then(|latin| self.first_installed(latin)),
            })
            .collect();
        self.families = Some(Arc::clone(families));
        self.clear_shaped();
    }

    /// 回退链里第一个装了的字族；先遇到 `system`、或一个都没装时为 `None`。
    fn first_installed(&self, list: &FamilyList) -> Option<String> {
        for name in &list.0 {
            if FamilyList::is_system(name) {
                return None;
            }
            if let Some(found) = self.family_name(name) {
                return Some(found);
            }
        }
        tracing::debug!(chain = ?list.0, "no family in the chain is installed");
        None
    }

    /// 光学字号（点）：SF 这类带 `opsz` 轴的字体在小字号用文本视觉尺寸，CoreText 对系统字体自动做，这里要显式给。
    /// 现在是整个画笔一个值（cosmic-text 的字体实例缓存没按它分键），界面里的小字号都在 20 pt 以下，落到同一档。
    pub fn set_optical_size(&mut self, points: Option<f32>) {
        #[cfg(target_os = "ios")]
        {
            let _ = points;
        }
        #[cfg(not(target_os = "ios"))]
        {
            self.optical_size = points;
            self.font_system.set_optical_size(points);
            self.clear_shaped();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Color;
    use crate::fonts::FontLibrary;
    use crate::text::font::FontSpec;

    #[test]
    fn char_edges_are_monotonic_and_match_total_width() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut painter = TextPainter::new(library);
        let style = TextStyle::new(FontSpec::new(24.0, 30.0), 12.0, Color::rgb(0, 0, 0), 1.0);
        assert_eq!(painter.char_edges("", &style), vec![0.0]);
        for sample in ["ni'hao", "今天天气", "kai'fa;kf"] {
            let edges = painter.char_edges(sample, &style);
            let total = painter.measure(sample, &style).width;
            assert_eq!(edges.len(), sample.chars().count() + 1);
            assert_eq!(edges[0], 0.0);
            assert_eq!(*edges.last().unwrap(), total);
            assert!(
                edges.windows(2).all(|pair| pair[0] <= pair[1]),
                "non-monotonic edges for {sample}: {edges:?}"
            );
            assert!(total > 0.0);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_missing_glyph_falls_back_to_system_font_and_hvgl_raster() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut painter = TextPainter::new(library);
        let style = TextStyle::new(FontSpec::new(28.0, 34.0), 14.0, Color::rgb(0, 0, 0), 1.0);

        // 1) 普通轮廓系统字体按需加载：`𝄞` 在 Apple Symbols.ttf，初次整形缺字后自动加载并重塑出字形
        let music_families = painter.trace_families("𝄞", &style);
        assert!(
            music_families.iter().any(|f| f.contains("Symbol")),
            "𝄞 应按需加载 Apple Symbols：{music_families:?}"
        );

        // 2) 扩展 G 生僻字（`𰻝` U+30EDD / `𰻞` U+30EDE）在 macOS 26+ 位于私有 hvgl 表的 PingFangUI.ttc，
        //    经 CoreText 兜底后能区分字形（非同款豆腐块），且宽度与正常汉字一致不挤字
        let face_w = painter.measure("面", &style).width;
        let biang_w = painter.measure("𰻝", &style).width;
        let phrase_w = painter.measure("𰻝𰻝面", &style).width;
        assert!(
            biang_w >= face_w * 0.85,
            "𰻝 宽度过窄（疑似退回豆腐块）：biang={biang_w}, face={face_w}"
        );
        assert!(
            phrase_w >= face_w * 2.7,
            "𰻝𰻝面 总宽应接近三个汉字（避免叠字）：phrase={phrase_w}, face={face_w}"
        );
        let edges = painter.char_edges("𰻝𰻝面", &style);
        assert_eq!(edges.len(), 4);
        assert!(edges[0] < edges[1] && edges[1] < edges[2] && edges[2] < edges[3]);
        assert!((edges[3] - phrase_w).abs() < 0.01);

        let mut c1 = Canvas::new(64, 48).unwrap();
        let mut c2 = Canvas::new(64, 48).unwrap();
        painter.draw(&mut c1, "𰻝", &style, 4.0, 4.0);
        painter.draw(&mut c2, "𰻞", &style, 4.0, 4.0);
        let p1 = c1.into_pixmap();
        let p2 = c2.into_pixmap();
        assert!(p1.data().iter().any(|&b| b != 0), "𰻝 应画出像素");
        assert!(p2.data().iter().any(|&b| b != 0), "𰻞 应画出像素");
        assert_ne!(
            p1.data(),
            p2.data(),
            "𰻝 与 𰻞 画出的位图应不同（不能都是同一张豆腐块）"
        );

        // 3) 彩色富文本路径同样走 CoreText 兜底且保留各自颜色
        let mut rich = Canvas::new(160, 48).unwrap();
        let red = Color::rgb(220, 30, 30);
        let blue = Color::rgb(20, 90, 220);
        let biang_len = "𰻝".len();
        painter.draw_colored(
            &mut rich,
            "𰻝面",
            &style,
            (4.0, 4.0),
            None,
            &[(0..biang_len, red), (biang_len.."𰻝面".len(), blue)],
        );
        let rich_pix = rich.into_pixmap();
        let has_red = rich_pix
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[3] > 120 && px[0] > px[2].saturating_add(40));
        let has_blue = rich_pix
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|px| px[3] > 120 && px[2] > px[0].saturating_add(40));
        assert!(
            has_red && has_blue,
            "富文本下 𰻝（红）与 面（蓝）都应正确着色"
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_missing_glyph_falls_back_to_system_font() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let mut painter = TextPainter::new(library);
        let style = TextStyle::new(FontSpec::new(24.0, 30.0), 12.0, Color::rgb(0, 0, 0), 1.0);
        // 泰文不在预载的字体清单里：按需回退到系统里能画它的字体，而不是落在界面字体上画成方块
        let families = painter.trace_families("\u{0E01}", &style);
        assert!(
            families.iter().all(|family| family != "Segoe UI"),
            "ก 应回退到能画泰文的系统字体：{families:?}"
        );
        let mut canvas = Canvas::new(120, 48).unwrap();
        let w = painter.draw(&mut canvas, "\u{0E01}", &style, 4.0, 4.0);
        assert!(w > 0.0);
        assert!(canvas.into_pixmap().data().iter().any(|&b| b != 0));
    }
}
