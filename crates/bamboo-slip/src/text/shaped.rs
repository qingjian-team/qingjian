//! 缓存的整形结果：一段纯文本在某个样式与折行宽下的全部行与字形（含已查好的字距），
//! 让排版量宽、画字、算光标落点共用同一遍 HarfBuzz 整形。

use cosmic_text::LayoutGlyph;

use super::TextSize;

pub(super) struct ShapedText {
    pub(super) size: TextSize,

    pub(super) runs: Vec<ShapedRun>,
}

pub(super) struct ShapedRun {
    pub(super) line_y: f32,

    pub(super) line_w: f32,

    pub(super) glyphs: Vec<ShapedGlyph>,
}

pub(super) struct ShapedGlyph {
    pub(super) glyph: LayoutGlyph,

    /// 该字形附带的 `trak` 字距（像素），绘制时累加到后续字形的 x 上。
    pub(super) tracking: f32,

    /// macOS 上 `swash` 无法栅格化（如 `PingFangUI.ttc` 的私有 `hvgl` 轮廓）而由 CoreText 兜底绘制的字簇；
    /// 正常字形一律为 `None`。
    #[cfg(target_os = "macos")]
    pub(super) fallback_text: Option<Box<str>>,
}
