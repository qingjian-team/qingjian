//! 主题：一份 `theme.json`（图层树 + 组件 + 颜色变量 + 文字样式）加当前外观（浅色 / 深色）。格式见 `docs/design/theme.md`；
//! 文件可以写注释与尾逗号（见 `jsonc.rs`）。
//!
//! 内置主题随 crate 编进来（`themes/<id>/theme.json`），第一次用到时解析一次；用户主题用 [`Theme::from_json`]。
//! 主题可以 `"extends": "<内置主题 id>"`，只写要改的部分（见 `extends.rs`）。
//! 渲染时引用不到的颜色、样式退回缺省值，加载时 [`validate`] 先把这类问题记成警告。

mod assets;
mod error;
mod extends;
pub(crate) mod file;
mod font;
mod jsonc;
mod keyboard;
mod legacy_keys;
mod library;
mod min_qingjian;
mod surface_files;
mod text_sizes;
mod text_weights;
mod user_fonts;
mod validate;

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use bamboo_slip::tiny_skia::Pixmap;
use bamboo_slip::{Color, FamilyTable, FontSpec, FontWeight, SvgImage};

/// 面板的圆角（点）。给壳与用例读，主题没写时是 `PanelSpec` 的缺省。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelCorners {
    pub radius: f32,
    pub cell_radius: f32,
}

pub use assets::decode_raster;
pub use error::ThemeError;
use font::FontFamilies;
pub use keyboard::KeyboardColors;
pub use library::ThemeLibrary;
pub use text_sizes::TextSizes;
pub use text_weights::TextWeights;
pub use user_fonts::UserFonts;

use assets::Assets;
use file::{ColorRef, FontRef, LockedAppearance, SCHEMA, ThemeFile};

mod menu;

/// 内置主题编进程序的图片：主题里写的路径与文件内容。
type EmbeddedFiles = &'static [(&'static str, &'static [u8])];

/// 内置主题：id、源文件与图片，按设置界面列出的顺序；第一个是缺省主题。
const BUILTINS: [(&str, &str, EmbeddedFiles); 10] = [
    (
        "qingjian",
        include_str!("../../themes/qingjian/theme.json"),
        &[],
    ),
    (
        "system-blue",
        include_str!("../../themes/system-blue/theme.json"),
        &[],
    ),
    (
        "wechat",
        include_str!("../../themes/wechat/theme.json"),
        &[],
    ),
    (
        "sujian",
        include_str!("../../themes/sujian/theme.json"),
        &[],
    ),
    ("glass", include_str!("../../themes/glass/theme.json"), &[]),
    ("slate", include_str!("../../themes/slate/theme.json"), &[]),
    (
        "sakura",
        include_str!("../../themes/sakura/theme.json"),
        &[
            (
                "images/character.png",
                include_bytes!("../../themes/sakura/images/character.png"),
            ),
            (
                "images/charm.png",
                include_bytes!("../../themes/sakura/images/charm.png"),
            ),
            (
                "images/cat.png",
                include_bytes!("../../themes/sakura/images/cat.png"),
            ),
            (
                "images/blossom.png",
                include_bytes!("../../themes/sakura/images/blossom.png"),
            ),
            (
                "images/bow.svg",
                include_bytes!("../../themes/sakura/images/bow.svg"),
            ),
            (
                "images/crown.svg",
                include_bytes!("../../themes/sakura/images/crown.svg"),
            ),
            (
                "images/heart.svg",
                include_bytes!("../../themes/sakura/images/heart.svg"),
            ),
            (
                "images/sparkle.svg",
                include_bytes!("../../themes/sakura/images/sparkle.svg"),
            ),
            (
                "images/petal.svg",
                include_bytes!("../../themes/sakura/images/petal.svg"),
            ),
            (
                "images/settings.svg",
                include_bytes!("../../themes/sakura/images/settings.svg"),
            ),
            (
                "images/chevron-left.svg",
                include_bytes!("../../themes/sakura/images/chevron-left.svg"),
            ),
            (
                "images/chevron-right.svg",
                include_bytes!("../../themes/sakura/images/chevron-right.svg"),
            ),
        ],
    ),
    (
        "dafeiyu",
        include_str!("../../themes/dafeiyu/theme.json"),
        &[
            (
                "images/girl-side.png",
                include_bytes!("../../themes/dafeiyu/images/girl-side.png"),
            ),
            (
                "images/girl-sleep.png",
                include_bytes!("../../themes/dafeiyu/images/girl-sleep.png"),
            ),
            (
                "images/girl-top.png",
                include_bytes!("../../themes/dafeiyu/images/girl-top.png"),
            ),
            (
                "images/bubble.svg",
                include_bytes!("../../themes/dafeiyu/images/bubble.svg"),
            ),
            (
                "images/chevron-left.svg",
                include_bytes!("../../themes/dafeiyu/images/chevron-left.svg"),
            ),
            (
                "images/chevron-right.svg",
                include_bytes!("../../themes/dafeiyu/images/chevron-right.svg"),
            ),
            (
                "images/settings.svg",
                include_bytes!("../../themes/dafeiyu/images/settings.svg"),
            ),
            (
                "images/speech-bubble.svg",
                include_bytes!("../../themes/dafeiyu/images/speech-bubble.svg"),
            ),
            (
                "images/waves.svg",
                include_bytes!("../../themes/dafeiyu/images/waves.svg"),
            ),
            (
                "images/whale.svg",
                include_bytes!("../../themes/dafeiyu/images/whale.svg"),
            ),
        ],
    ),
    (
        "miku",
        include_str!("../../themes/miku/theme.json"),
        &[
            (
                "images/miku-side.png",
                include_bytes!("../../themes/miku/images/miku-side.png"),
            ),
            (
                "images/miku-sleep.png",
                include_bytes!("../../themes/miku/images/miku-sleep.png"),
            ),
            (
                "images/miku-top.png",
                include_bytes!("../../themes/miku/images/miku-top.png"),
            ),
            (
                "images/chevron-left.svg",
                include_bytes!("../../themes/miku/images/chevron-left.svg"),
            ),
            (
                "images/chevron-right.svg",
                include_bytes!("../../themes/miku/images/chevron-right.svg"),
            ),
            (
                "images/corner-accent.svg",
                include_bytes!("../../themes/miku/images/corner-accent.svg"),
            ),
            (
                "images/equalizer.svg",
                include_bytes!("../../themes/miku/images/equalizer.svg"),
            ),
            (
                "images/music-note.svg",
                include_bytes!("../../themes/miku/images/music-note.svg"),
            ),
            (
                "images/panel-horizontal.svg",
                include_bytes!("../../themes/miku/images/panel-horizontal.svg"),
            ),
            (
                "images/panel-status.svg",
                include_bytes!("../../themes/miku/images/panel-status.svg"),
            ),
            (
                "images/panel-vertical.svg",
                include_bytes!("../../themes/miku/images/panel-vertical.svg"),
            ),
            (
                "images/settings.svg",
                include_bytes!("../../themes/miku/images/settings.svg"),
            ),
        ],
    ),
    (
        "bocchi",
        include_str!("../../themes/bocchi/theme.json"),
        &[
            (
                "images/amp.png",
                include_bytes!("../../themes/bocchi/images/amp.png"),
            ),
            (
                "images/girl-box.png",
                include_bytes!("../../themes/bocchi/images/girl-box.png"),
            ),
            (
                "images/girl-side.png",
                include_bytes!("../../themes/bocchi/images/girl-side.png"),
            ),
            (
                "images/girl-top.png",
                include_bytes!("../../themes/bocchi/images/girl-top.png"),
            ),
            (
                "images/audio-cable.svg",
                include_bytes!("../../themes/bocchi/images/audio-cable.svg"),
            ),
            (
                "images/chevron-left.svg",
                include_bytes!("../../themes/bocchi/images/chevron-left.svg"),
            ),
            (
                "images/chevron-right.svg",
                include_bytes!("../../themes/bocchi/images/chevron-right.svg"),
            ),
            (
                "images/note-gold.svg",
                include_bytes!("../../themes/bocchi/images/note-gold.svg"),
            ),
            (
                "images/note.svg",
                include_bytes!("../../themes/bocchi/images/note.svg"),
            ),
            (
                "images/pick.svg",
                include_bytes!("../../themes/bocchi/images/pick.svg"),
            ),
            (
                "images/settings.svg",
                include_bytes!("../../themes/bocchi/images/settings.svg"),
            ),
            (
                "images/star-pink.svg",
                include_bytes!("../../themes/bocchi/images/star-pink.svg"),
            ),
            (
                "images/star.svg",
                include_bytes!("../../themes/bocchi/images/star.svg"),
            ),
        ],
    ),
];

/// 最底层的主题：没写 `extends` 的主题都以它为底，它自己不再往下找。
const ROOT_THEME: &str = "qingjian";

/// 引用不到的文字样式退回这个（点）。
const FALLBACK_FONT: FontSpec = FontSpec::new(16.0, 19.0);

#[derive(Debug, Clone)]
pub struct Theme {
    /// 解析后的主题文件，同一主题的浅色 / 深色共用。
    file: Arc<ThemeFile>,

    /// 用深色那一套值。
    dark: bool,

    /// 图片与字体素材，同一主题的浅色 / 深色共用。用户主题读目录时就填好；
    /// 内置主题第一次画到才从 `embedded` 解码：内置主题有好几个带图的，而一次只画一个。
    assets: Arc<OnceLock<Assets>>,

    /// 内置主题编进程序的图片；别的主题为空。
    embedded: EmbeddedFiles,

    /// 字族表与命名样式，同一主题的浅色 / 深色共用。
    families: Arc<FontFamilies>,

    /// 设置里的字号，盖过主题的。
    sizes: TextSizes,

    /// 设置里的字重，盖过主题的；节点上自己写了字重的（键位提示的键帽字）不动。
    weights: TextWeights,

    /// 设置里选的字体（见 [`Theme::with_user_fonts`]）。
    user_fonts: UserFonts,

    /// 候选窗口整体缩放倍数（`[general] candidate_window_size`，1.0 为原尺寸）；
    /// 只作用于候选窗渲染，字号、间距与投影一起缩放。
    window_scale: f32,

    /// 设置里关了过渡动画时为 `false`：过渡直接跳到终点，循环动画停在第一帧。
    animations: bool,
}

impl Theme {
    /// 缺省内置主题，浅色。
    pub fn light() -> Self {
        Self::default_builtin().clone()
    }

    /// 缺省内置主题，深色。
    pub fn dark() -> Self {
        Self::default_builtin().with_dark(true)
    }

    /// 按 id 找内置主题；没有这个 id 时为 `None`。
    pub fn builtin(id: &str, dark: bool) -> Option<Self> {
        builtins()
            .iter()
            .find(|theme| theme.id() == id)
            .map(|theme| theme.with_dark(dark))
    }

    /// 全部内置主题（浅色），按设置界面列出的顺序。
    pub fn builtins() -> &'static [Theme] {
        builtins()
    }

    /// 从 `theme.json` 的内容读主题。可以 `extends` 内置主题；引用不到的名字只记警告。
    /// 没写 `extends` 时以青简绿为底（青简绿自己除外）。
    pub fn from_json(json: &str, dark: bool) -> Result<Self, ThemeError> {
        let mut value = jsonc::parse(json).map_err(|source| ThemeError::Syntax {
            file: surface_files::THEME_FILE.to_owned(),
            source,
        })?;
        legacy_keys::rename(&mut value);
        Self::from_value(value, &[], dark)
    }

    /// 读主题目录：`dir/theme.json`、同目录的显示面文件（见 `surface_files.rs`），加它们用到的图片与字体（路径相对 `dir`）。
    pub fn from_dir(dir: &Path, dark: bool) -> Result<Self, ThemeError> {
        let source = surface_files::read_dir(dir)?;
        let inherited = extends::base_id(&source.value).map_or(&[][..], |id| builtin_files(&id));
        let mut theme = Self::from_value(source.value, &source.surfaces, dark)?;
        theme.assets = Arc::new(OnceLock::from(Assets::load(&theme.file, dir, inherited)));
        Ok(theme)
    }

    /// `surfaces` 是写了内容的显示面文件，结构报错时用来指出文件。
    fn from_value(
        value: serde_json::Value,
        surfaces: &[&str],
        dark: bool,
    ) -> Result<Self, ThemeError> {
        let value = extends::resolve(value, &builtin_source, ROOT_THEME)?;
        let file: ThemeFile = surface_files::deserialize(value, surfaces)?;
        if file.schema > SCHEMA {
            tracing::warn!(
                id = file.meta.id,
                schema = file.schema,
                supported = SCHEMA,
                "theme schema is newer than supported; drawing only the parts it knows"
            );
        }
        for problem in validate::problems(&file) {
            tracing::warn!(id = file.meta.id, "theme problem: {problem}");
        }
        let theme = Self {
            families: Arc::new(FontFamilies::new(&file.text, &UserFonts::default())),
            sizes: TextSizes::default(),
            weights: TextWeights::default(),
            user_fonts: UserFonts::default(),
            window_scale: 1.0,
            animations: true,
            file: Arc::new(file),
            dark,
            assets: Arc::default(),
            embedded: &[],
        };
        Ok(theme.with_dark(dark))
    }

    /// 主题里不认识的条件（`when` 与条件颜色的 `if`），每条带它写在哪；都认得为空。
    /// 加载时只记警告，导入主题前用它拒绝写错的。
    pub fn invalid_conditions(&self) -> Vec<String> {
        validate::invalid_conditions(&self.file)
    }

    /// 现在用的是不是深色外观（锁定外观时是锁定的那种）。
    pub(crate) fn is_dark(&self) -> bool {
        self.dark
    }

    /// 同一主题换外观；主题锁定了外观（`meta.appearance`）时不换。
    pub fn with_dark(&self, dark: bool) -> Self {
        Self {
            file: Arc::clone(&self.file),
            dark: self.locked_dark().unwrap_or(dark),
            assets: Arc::clone(&self.assets),
            embedded: self.embedded,
            families: Arc::clone(&self.families),
            sizes: self.sizes,
            weights: self.weights,
            user_fonts: self.user_fonts.clone(),
            window_scale: self.window_scale,
            animations: self.animations,
        }
    }

    /// 同一主题换上设置里的字号。
    pub fn with_text_sizes(&self, sizes: TextSizes) -> Self {
        Self {
            sizes,
            ..self.clone()
        }
    }

    /// 同一主题换上候选窗口的整体缩放（1.0 为原尺寸）。不合理的值按 1.0 处理，
    /// 并且只收 50%–200%，避免配置写错把窗口缩没或撑爆。
    pub fn with_window_scale(&self, scale: f32) -> Self {
        let window_scale = if scale.is_finite() && scale > 0.0 {
            scale.clamp(0.5, 2.0)
        } else {
            1.0
        };
        Self {
            window_scale,
            ..self.clone()
        }
    }

    /// 候选窗口的整体缩放倍数；设置界面用它区分预览缓存。
    pub fn window_scale(&self) -> f32 {
        self.window_scale
    }

    /// 同一主题换上设置里的字重。
    pub fn with_text_weights(&self, weights: TextWeights) -> Self {
        Self {
            weights,
            ..self.clone()
        }
    }

    /// 换上设置里选的字体：主题的缺省字族与候选、注释、序号、拼音的字族都让给候选字体，
    /// 否则写死了字族的主题（樱花的宋体、大肥鱼的苹方 / 微软雅黑）里选字体没有效果（#957）。
    /// 译文字体只用在译文上；`annotation` 样式的拼音、页码这些跟着候选字体。
    pub fn with_user_fonts(&self, fonts: UserFonts) -> Self {
        if fonts == self.user_fonts {
            return self.clone();
        }
        Self {
            families: Arc::new(FontFamilies::new(&self.file.text, &fonts)),
            user_fonts: fonts,
            ..self.clone()
        }
    }

    /// 主题自己写的字重（不算设置里的）：设置界面拿它当字重框的初始值。
    pub fn theme_weight(&self, name: &str) -> Option<u16> {
        self.families.style(name).map(|spec| spec.weight.0)
    }

    /// 拼音行在主题里的基准字重：有 `preedit` 样式用它，否则与借用的 `annotation` 样式一致。
    pub fn preedit_theme_weight(&self) -> Option<u16> {
        self.theme_weight("preedit")
            .or_else(|| self.theme_weight("annotation"))
    }

    /// 同一主题换上设置里的动画开关。
    pub fn with_animations(&self, animations: bool) -> Self {
        Self {
            animations,
            ..self.clone()
        }
    }

    pub(crate) fn animations(&self) -> bool {
        self.animations
    }

    /// 设置里的候选字号相对主题的比例：表格行高与键位提示键盘跟着它缩放。
    pub(crate) fn candidate_scale(&self) -> f32 {
        self.sizes.ratio("candidate", |name| self.theme_size(name))
    }

    /// 主题自己写的字号（不算设置里的）：设置界面拿它当字号框的初始值。
    pub fn theme_size(&self, name: &str) -> Option<f32> {
        self.families.style(name).map(|spec| spec.size)
    }

    /// 拼音行实际画出来的字号（点），设置里的字号算在内：主题有 `preedit` 样式按它，否则按借用的 `annotation` 样式。
    pub fn preedit_size(&self) -> f32 {
        let name = if self.theme_size("preedit").is_some() {
            "preedit"
        } else {
            "annotation"
        };
        self.sizes.preedit.unwrap_or_else(|| self.font(name).size)
    }

    /// 设置里单独设了拼音字号。
    pub(crate) fn sizes_preedit(&self) -> bool {
        self.sizes.preedit.is_some()
    }

    /// 设置里单独设了序号字号。
    pub(crate) fn sizes_index(&self) -> bool {
        self.sizes.index.is_some()
    }

    /// 序号与页码实际画出来的字号（点），设置里的字号算在内。
    pub fn index_size(&self) -> f32 {
        self.font("index").size
    }

    /// 手机键盘每个键的圆角（主题 `keyboard.touch_key_radius`，点）；主题没写是 `None`，手机壳用自己的缺省。
    pub fn touch_key_radius(&self) -> Option<f32> {
        self.file.keyboard.touch_key_radius
    }

    /// 手机键盘整块的圆角（主题 `keyboard.touch_radius`，点）；主题没写是 `None`。
    pub fn touch_radius(&self) -> Option<f32> {
        self.file.keyboard.touch_radius
    }

    /// 主题 id。
    pub fn id(&self) -> &str {
        &self.file.meta.id
    }

    /// 显示名。
    pub fn name(&self) -> &str {
        &self.file.meta.name
    }

    pub fn author(&self) -> &str {
        &self.file.meta.author
    }

    /// 主题自己的版本号，没写是空的。
    pub fn version(&self) -> &str {
        &self.file.meta.version
    }

    /// SPDX 许可证标识。
    pub fn license(&self) -> &str {
        &self.file.meta.license
    }

    /// 样式里写到的系统字族名（不含 `system`）。壳按名字查出字体文件，交给 [`crate::Renderer::load_theme_fonts`]。
    /// 主题变量按当前外观取的颜色（`surface`、`accent`…）；没有这个变量时为 `None`。
    /// 渲染器之外还要配色的地方用（手机壳的候选条底色、键盘）。
    pub fn variable(&self, name: &str) -> Option<Color> {
        self.file
            .variables
            .get(name)
            .map(|value| value.get(self.dark).0)
    }

    pub fn font_families(&self) -> Vec<String> {
        self.families.table().names()
    }

    /// 随主题带的字体文件（已检查在主题目录里）。
    pub fn font_files(&self) -> &[PathBuf] {
        self.assets().fonts()
    }

    fn assets(&self) -> &Assets {
        self.assets.get_or_init(|| {
            if self.embedded.is_empty() {
                Assets::default()
            } else {
                Assets::embedded(&self.file, self.embedded)
            }
        })
    }

    fn default_builtin() -> &'static Theme {
        &builtins()[0]
    }

    /// 锁定的外观：`Some(true)` 只有深色，`Some(false)` 只有浅色。
    pub fn locked_dark(&self) -> Option<bool> {
        self.file
            .meta
            .appearance
            .map(|appearance| appearance == LockedAppearance::Dark)
    }

    /// 候选窗口根的圆角（点）。主题把窗口半径写成 0 就是方角主题（墨岩那种）：
    /// 壳据此决定要不要垫系统材质——Windows 11 的亚克力由 DWM 自己按圆角裁，
    /// 方角主题垫上去反而会被裁回圆角。
    pub fn window_radius(&self) -> f32 {
        crate::theme::file::node::NodeKind::radius_of(&self.file().windows.vertical.kind)
    }

    /// 符号 / 翻译 / 搜索 / 表情面板的圆角。方角主题（墨岩）这里是 0。
    pub fn panel_corners(&self) -> PanelCorners {
        PanelCorners {
            radius: self.file().panel.radius,
            cell_radius: self.file().panel.cell_radius,
        }
    }

    pub(crate) fn file(&self) -> &ThemeFile {
        &self.file
    }

    /// 颜色引用按当前外观取值；变量不存在时透明。
    pub(crate) fn color(&self, color: &ColorRef) -> Color {
        match color {
            ColorRef::Literal(color) => *color,
            ColorRef::Variable(name) => self
                .file
                .variables
                .get(name)
                .map_or(Color::rgba(0, 0, 0, 0), |value| value.get(self.dark).0),
        }
    }

    /// 主题里写的图片路径对应的位图；没有、没读进来或是 SVG 时为 `None`。
    pub(crate) fn image(&self, path: &str) -> Option<Arc<Pixmap>> {
        self.assets().image(path)
    }

    /// 主题里写的 SVG 图片；没有、没读进来或不是 SVG 时为 `None`。
    pub(crate) fn svg(&self, path: &str) -> Option<Arc<SvgImage>> {
        self.assets().svg(path)
    }

    /// 命名文字样式（点）。
    pub(crate) fn font(&self, name: &str) -> FontSpec {
        let spec = self.style(name).unwrap_or(FALLBACK_FONT);
        text_sizes::scaled(spec, self.sizes.ratio(name, |base| self.theme_size(base)))
    }

    /// 主题里的命名样式，候选字换上设置里的字重。
    fn style(&self, name: &str) -> Option<FontSpec> {
        let spec = self.families.style(name)?;
        Some(match self.weights.candidate {
            Some(weight) if name == "candidate" => FontSpec {
                weight: FontWeight(weight),
                ..spec
            },
            _ => spec,
        })
    }

    /// 字族表，画笔按 [`bamboo_slip::FamilyId`] 查回退链；两份 `Theme` 共用同一张表时指针相同。
    pub(crate) fn families(&self) -> &Arc<FamilyTable> {
        self.families.table()
    }

    /// 节点里的 `font`：样式名，或在样式上改字号 / 字重。
    /// 在样式上写死的字号也按设置里那个样式的比例缩放（手机候选条在 `candidate` 上写 19 点，用户调大候选字号时它跟着大）。
    pub(crate) fn font_ref(&self, font: &FontRef) -> FontSpec {
        self.resolve_font(font, |base| base)
    }

    /// 同 [`Self::font_ref`]，给候选窗里的文字用：`index` 样式再换上设置里的序号字体与字重。
    /// 键位提示与符号面板的小字也借用 `index`，它们不是序号，用 [`Self::font_ref`]。
    pub(crate) fn window_font_ref(&self, font: &FontRef) -> FontSpec {
        if font.base() != Some("index") {
            return self.font_ref(font);
        }
        self.resolve_font(font, |base| FontSpec {
            family: self.families.index().unwrap_or(base.family),
            weight: self.weights.index.map_or(base.weight, FontWeight),
            ..base
        })
    }

    /// 同 [`Self::font_ref`]，给拼音行用：换上设置里的拼音字体、字号与字重。
    /// 节点只写样式名 `annotation`、主题又有 `preedit` 样式的，用 `preedit`：以青简绿为底的主题加一项样式就能单独改拼音。
    /// 手机候选条高度紧，写成 `{ "base": "annotation" }` 留在译文样式上。
    /// 不管用哪种样式，单独设了拼音字号时都按它缩放。
    pub(crate) fn preedit_font_ref(&self, font: &FontRef) -> FontSpec {
        let adjust = |base: FontSpec| FontSpec {
            family: self.families.preedit().unwrap_or(base.family),
            weight: self.weights.preedit.map_or(base.weight, FontWeight),
            ..base
        };
        let Some(name) = font.base() else {
            let applied = font.apply(adjust(FALLBACK_FONT));
            return match self.sizes.preedit {
                Some(wanted) if applied.size > 0.0 => {
                    text_sizes::scaled(applied, wanted / applied.size)
                }
                _ => applied,
            };
        };
        let borrowed = matches!(font, FontRef::Named(name) if name == "annotation");
        let name = if borrowed && self.families.style("preedit").is_some() {
            "preedit"
        } else {
            name
        };
        let base = self.style(name).unwrap_or(FALLBACK_FONT);
        let ratio = match self.sizes.preedit {
            Some(wanted) if base.size > 0.0 => wanted / base.size,
            _ => self.sizes.ratio(name, |base| self.theme_size(base)),
        };
        text_sizes::scaled(font.apply(adjust(base)), ratio)
    }

    /// 同 [`Self::font_ref`]，给译文用：再换上设置里的译文字体与字重。
    pub(crate) fn annotation_font_ref(&self, font: &FontRef) -> FontSpec {
        self.resolve_font(font, |base| FontSpec {
            family: self.families.annotation().unwrap_or(base.family),
            weight: self.weights.annotation.map_or(base.weight, FontWeight),
            ..base
        })
    }

    fn resolve_font(&self, font: &FontRef, adjust: impl Fn(FontSpec) -> FontSpec) -> FontSpec {
        let Some(name) = font.base() else {
            return font.apply(adjust(FALLBACK_FONT));
        };
        let ratio = self.sizes.ratio(name, |base| self.theme_size(base));
        let base = self.style(name).unwrap_or(FALLBACK_FONT);
        text_sizes::scaled(font.apply(adjust(base)), ratio)
    }

    /// 当前外观下的文字覆盖率 gamma。
    pub(crate) fn text_gamma(&self) -> f32 {
        self.file.text.gamma.get(self.dark)
    }
}

/// 解析好的内置主题，第一次用到时解析。内置主题是随包的，解析失败是 bug。
fn builtins() -> &'static [Theme] {
    static THEMES: OnceLock<Vec<Theme>> = OnceLock::new();
    THEMES.get_or_init(|| {
        BUILTINS
            .iter()
            .map(|(id, source, files)| {
                let mut theme = Theme::from_json(source, false)
                    .unwrap_or_else(|error| panic!("内置主题 {id} 解析失败：{error}"));
                debug_assert_eq!(theme.id(), *id, "内置主题 id 与目录名不一致");
                theme.embedded = files;
                theme
            })
            .collect()
    })
}

/// 内置主题编进程序的图片；不是内置主题为空。
fn builtin_files(id: &str) -> EmbeddedFiles {
    BUILTINS
        .iter()
        .find(|(builtin, ..)| *builtin == id)
        .map_or(&[], |(.., files)| *files)
}

/// `extends` 按 id 找内置主题的源文件。
fn builtin_source(id: &str) -> Option<&'static str> {
    BUILTINS
        .iter()
        .find(|(builtin, ..)| *builtin == id)
        .map(|(_, source, _)| *source)
}

#[cfg(test)]
mod tests;
