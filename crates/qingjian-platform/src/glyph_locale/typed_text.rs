//! 用户正在打的文字，决定显示面上汉字的地区字形。

use qingjian_core::TraditionalVariant;

/// 越南语、英文这类拉丁字母的输入算在中文那一侧：画的汉字只有「中」「英」「越」这类状态字，跟简繁设置走。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypedText {
    /// 中文，按简繁输出挑字形。
    Chinese(TraditionalVariant),

    /// 日语输入法。
    Japanese,

    /// 韩语输入法。
    Korean,
}

impl TypedText {
    /// 交给渲染器的 locale（`Renderer::set_locale` / `Mode::locale`）。
    pub fn glyph_locale(self) -> &'static str {
        match self {
            Self::Chinese(TraditionalVariant::Off) => "zh-CN",
            Self::Chinese(TraditionalVariant::Taiwan | TraditionalVariant::Standard) => "zh-TW",
            Self::Chinese(TraditionalVariant::Hongkong) => "zh-HK",
            Self::Japanese => "ja",
            Self::Korean => "ko",
        }
    }
}
