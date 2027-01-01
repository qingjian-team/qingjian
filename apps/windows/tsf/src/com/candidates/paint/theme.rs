//! 进程内候选窗的画法主题：字体、配色、间距。
//!
//! 配色优先用 Server 从主题解析下发的 [`CandidateSkin`]（背景、文字层级、高亮与高亮上的字色），
//! 没有时退回内置的浅 / 深两套。字族也按主题首选取，缺省用 `Microsoft YaHei UI`。
//! TSF 进程里读不到用户主题目录，所以主题文件本身仍由 Server 读。

use qingjian_platform::protocol::{CandidatePalette, CandidateSkin};
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, DeleteObject,
    FF_DONTCARE, HFONT, OUT_TT_PRECIS, VARIABLE_PITCH,
};
use windows::core::PCWSTR;

/// 常规字重；windows crate 未导出。
const FW_NORMAL: i32 = 400;

const DEFAULT_FAMILY: &str = "Microsoft YaHei UI";

/// COLORREF 低位到高位是 R、G、B。
pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

/// 主题下发的 `0xRRGGBB` 换成 GDI 的 COLORREF（低字节是红）。
fn colorref(value: u32) -> COLORREF {
    rgb(
        ((value >> 16) & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    )
}

/// 浅色 / 深色两套配色。取色优先来自主题，主题没给时用内置缺省。
struct Palette {
    text_color: COLORREF,
    gloss_color: COLORREF,
    pos_color: COLORREF,
    fresh_color: COLORREF,
    index_color: COLORREF,
    cloud_color: COLORREF,
    background: COLORREF,
    border: COLORREF,
    highlight: COLORREF,
    highlight_text_color: COLORREF,
    highlight_gloss_color: COLORREF,
    highlight_pos_color: COLORREF,
    highlight_index_color: COLORREF,
    highlight_fresh_color: COLORREF,
    highlight_cloud_color: COLORREF,
}

impl Palette {
    /// 沿用原来的缺省浅色：高亮行仍用普通行字色。
    fn light() -> Self {
        Self {
            text_color: rgb(0x1d, 0x1d, 0x1f),
            gloss_color: rgb(0x6b, 0x6b, 0x70),
            pos_color: rgb(0xa0, 0xa0, 0xa6),
            fresh_color: rgb(0xff, 0x95, 0x00),
            index_color: rgb(0xa0, 0xa0, 0xa6),
            cloud_color: rgb(0x30, 0xb0, 0xc7),
            background: rgb(0xf8, 0xf8, 0xf8),
            border: rgb(0xd8, 0xd8, 0xdd),
            highlight: rgb(0xcf, 0xe4, 0xf9),
            highlight_text_color: rgb(0x1d, 0x1d, 0x1f),
            highlight_gloss_color: rgb(0x6b, 0x6b, 0x70),
            highlight_pos_color: rgb(0xa0, 0xa0, 0xa6),
            highlight_index_color: rgb(0xa0, 0xa0, 0xa6),
            highlight_fresh_color: rgb(0xff, 0x95, 0x00),
            highlight_cloud_color: rgb(0x30, 0xb0, 0xc7),
        }
    }

    /// 沿用原来的缺省深色。
    fn dark() -> Self {
        Self {
            text_color: rgb(0xf5, 0xf5, 0xf7),
            gloss_color: rgb(0xae, 0xae, 0xb2),
            pos_color: rgb(0x8e, 0x8e, 0x93),
            fresh_color: rgb(0xff, 0x9f, 0x0a),
            index_color: rgb(0x8e, 0x8e, 0x93),
            cloud_color: rgb(0x40, 0xc8, 0xe0),
            background: rgb(0x2a, 0x2a, 0x2c),
            border: rgb(0x3c, 0x3c, 0x40),
            highlight: rgb(0x2f, 0x4d, 0x72),
            highlight_text_color: rgb(0xf5, 0xf5, 0xf7),
            highlight_gloss_color: rgb(0xae, 0xae, 0xb2),
            highlight_pos_color: rgb(0x8e, 0x8e, 0x93),
            highlight_index_color: rgb(0x8e, 0x8e, 0x93),
            highlight_fresh_color: rgb(0xff, 0x9f, 0x0a),
            highlight_cloud_color: rgb(0x40, 0xc8, 0xe0),
        }
    }

    fn from_skin(palette: &CandidatePalette) -> Self {
        Self {
            text_color: colorref(palette.text),
            gloss_color: colorref(palette.gloss),
            pos_color: colorref(palette.pos),
            fresh_color: colorref(palette.fresh),
            index_color: colorref(palette.index),
            cloud_color: colorref(palette.cloud),
            background: colorref(palette.background),
            border: colorref(palette.border),
            highlight: colorref(palette.highlight),
            highlight_text_color: colorref(palette.highlight_text),
            highlight_gloss_color: colorref(palette.highlight_gloss),
            highlight_pos_color: colorref(palette.highlight_pos),
            highlight_index_color: colorref(palette.highlight_index),
            highlight_fresh_color: colorref(palette.highlight_fresh),
            highlight_cloud_color: colorref(palette.highlight_cloud),
        }
    }
}

/// 一套配色 + 按 DPI 造好的字体。字体是 GDI 资源，`Drop` 里删。
pub(crate) struct Theme {
    pub(crate) text_font: HFONT,

    /// 云联想、编码与提示这些小字：字族、字重与候选一样，字号与译文一样。
    pub(crate) small_font: HFONT,

    /// 拼音行。
    pub(crate) preedit_font: HFONT,

    /// 译文可用的字体，按顺序用第一个字都全的：选的几种，再是候选的字族、内置字体；至少有一个。
    pub(crate) annotation_fonts: Vec<HFONT>,

    pub(crate) index_font: HFONT,

    pub(crate) text_color: COLORREF,

    pub(crate) gloss_color: COLORREF,

    pub(crate) pos_color: COLORREF,

    /// 生词译文，比普通译文醒目。
    pub(crate) fresh_color: COLORREF,

    pub(crate) index_color: COLORREF,

    /// 云联想的云朵与文字。
    pub(crate) cloud_color: COLORREF,

    pub(crate) background: COLORREF,

    /// 窗口描边（GDI 画不出柔和投影，用一圈淡边把窗口与背景分开）。
    pub(crate) border: COLORREF,

    /// 当前候选的高亮底色。
    pub(crate) highlight: COLORREF,

    highlight_text_color: COLORREF,

    highlight_gloss_color: COLORREF,

    highlight_pos_color: COLORREF,

    highlight_index_color: COLORREF,

    highlight_fresh_color: COLORREF,

    highlight_cloud_color: COLORREF,

    /// 窗口内边距（已按 DPI 缩放）。
    pub(crate) padding: i32,

    /// 行内上下留白。
    pub(crate) row_padding: i32,

    /// 列间距。
    pub(crate) column_gap: i32,

    /// 窗口圆角半径。
    pub(crate) corner_radius: i32,
}

/// 候选、拼音、译文、序号四处字高（像素）与字重。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FontSpecs {
    pub(crate) candidate: (i32, Option<u16>),
    pub(crate) preedit: (i32, Option<u16>),
    pub(crate) annotation: (i32, Option<u16>),
    pub(crate) index: (i32, Option<u16>),
}

impl Theme {
    /// `fonts` 是按 `dpi` 换算好的像素高度与字重（负值在 [`create_font`] 里加）：
    /// 字号来自 Server 下发的设置，缺省沿用 Server 的 16 / 12 像素。
    pub(crate) fn new(
        dpi: u32,
        dark: bool,
        fonts: FontSpecs,
        skin: Option<&CandidateSkin>,
    ) -> Self {
        let scale = |px: i32| (px * dpi as i32) / 96;
        let weight = |weight: Option<u16>| weight.map_or(FW_NORMAL, i32::from);
        let family = skin
            .and_then(|skin| skin.font_family.as_deref())
            .filter(|name| !name.is_empty())
            .unwrap_or(DEFAULT_FAMILY);
        let preedit_family = skin
            .and_then(|skin| skin.preedit_font_family.as_deref())
            .filter(|name| !name.is_empty())
            .unwrap_or(family);
        let index_family = skin
            .and_then(|skin| skin.index_font_family.as_deref())
            .filter(|name| !name.is_empty())
            .unwrap_or(family);
        let (candidate, candidate_weight) = fonts.candidate;
        let (preedit, preedit_weight) = fonts.preedit;
        let (annotation, annotation_weight) = fonts.annotation;
        let (index, index_weight) = fonts.index;
        let annotation_fonts = skin
            .map_or(&[][..], |skin| &skin.annotation_font_families)
            .iter()
            .map(String::as_str)
            .chain([family, DEFAULT_FAMILY])
            .map(|family| create_font(-annotation.max(1), weight(annotation_weight), family))
            .collect();
        let palette = match skin {
            Some(skin) if dark => Palette::from_skin(&skin.dark),
            Some(skin) => Palette::from_skin(&skin.light),
            None if dark => Palette::dark(),
            None => Palette::light(),
        };
        let corner_radius = skin.map_or(8, |skin| i32::from(skin.corner_radius));
        Self {
            text_font: create_font(-candidate.max(1), weight(candidate_weight), family),
            small_font: create_font(-annotation.max(1), weight(candidate_weight), family),
            preedit_font: create_font(-preedit.max(1), weight(preedit_weight), preedit_family),
            annotation_fonts,
            index_font: create_font(-index.max(1), weight(index_weight), index_family),
            text_color: palette.text_color,
            gloss_color: palette.gloss_color,
            pos_color: palette.pos_color,
            fresh_color: palette.fresh_color,
            index_color: palette.index_color,
            cloud_color: palette.cloud_color,
            background: palette.background,
            border: palette.border,
            highlight: palette.highlight,
            highlight_text_color: palette.highlight_text_color,
            highlight_gloss_color: palette.highlight_gloss_color,
            highlight_pos_color: palette.highlight_pos_color,
            highlight_index_color: palette.highlight_index_color,
            highlight_fresh_color: palette.highlight_fresh_color,
            highlight_cloud_color: palette.highlight_cloud_color,
            padding: scale(8),
            row_padding: scale(4),
            column_gap: scale(8),
            corner_radius: scale(corner_radius),
        }
    }

    /// 高亮行上的候选词颜色。
    pub(crate) fn text(&self, highlighted: bool) -> COLORREF {
        if highlighted {
            self.highlight_text_color
        } else {
            self.text_color
        }
    }

    /// 高亮行上的译文 / 辅码颜色。
    pub(crate) fn gloss(&self, highlighted: bool) -> COLORREF {
        if highlighted {
            self.highlight_gloss_color
        } else {
            self.gloss_color
        }
    }

    /// 高亮行上的提示 / 弱文字颜色。
    pub(crate) fn pos(&self, highlighted: bool) -> COLORREF {
        if highlighted {
            self.highlight_pos_color
        } else {
            self.pos_color
        }
    }

    /// 高亮行上的序号 / 页码颜色。
    pub(crate) fn index(&self, highlighted: bool) -> COLORREF {
        if highlighted {
            self.highlight_index_color
        } else {
            self.index_color
        }
    }

    /// 高亮行上的生词译文颜色。
    pub(crate) fn fresh(&self, highlighted: bool) -> COLORREF {
        if highlighted {
            self.highlight_fresh_color
        } else {
            self.fresh_color
        }
    }

    /// 高亮行上的云端候选与云朵颜色。
    pub(crate) fn cloud(&self, highlighted: bool) -> COLORREF {
        if highlighted {
            self.highlight_cloud_color
        } else {
            self.cloud_color
        }
    }
}

impl Drop for Theme {
    fn drop(&mut self) {
        let fonts = [
            self.text_font,
            self.small_font,
            self.preedit_font,
            self.index_font,
        ];
        for font in fonts.into_iter().chain(self.annotation_fonts.drain(..)) {
            if !font.is_invalid() {
                let _ = unsafe { DeleteObject(font.into()) };
            }
        }
    }
}

/// 缺字由 GDI 字体链回落。`height` 为负的字符高度。
fn create_font(height: i32, weight: i32, family: &str) -> HFONT {
    let family: Vec<u16> = family.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        CreateFontW(
            height,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_TT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            (VARIABLE_PITCH.0 | FF_DONTCARE.0) as u32,
            PCWSTR(family.as_ptr()),
        )
    }
}

#[cfg(test)]
pub(super) mod tests {
    use qingjian_platform::protocol::{CandidatePalette, CandidateSkin};

    use super::{FontSpecs, Theme, rgb};

    pub(in crate::com::candidates::paint) fn default_fonts() -> FontSpecs {
        FontSpecs {
            candidate: (16, None),
            preedit: (12, None),
            annotation: (12, None),
            index: (11, None),
        }
    }

    pub(in crate::com::candidates::paint) fn skin() -> CandidateSkin {
        let light = CandidatePalette {
            background: 0xFAF9F8,
            border: 0xE6DFDC,
            text: 0x1F2328,
            gloss: 0x4B5563,
            pos: 0x6B7280,
            index: 0x6B7280,
            fresh: 0xA34912,
            cloud: 0x315E8C,
            highlight: 0xC22133,
            highlight_text: 0xFFFFFF,
            highlight_gloss: 0xFFE9EB,
            highlight_pos: 0xFFE0E4,
            highlight_index: 0xFFE0E4,
            highlight_fresh: 0xFFEACB,
            highlight_cloud: 0xDCEEFF,
        };
        CandidateSkin {
            light,
            dark: light,
            corner_radius: 10,
            font_family: None,
            annotation_font_families: Vec::new(),
            preedit_font_family: None,
            index_font_family: None,
        }
    }

    #[test]
    fn skin_supplies_background_highlight_and_foreground_colors() {
        let skin = skin();
        let theme = Theme::new(96, false, default_fonts(), Some(&skin));
        assert_eq!(theme.background, rgb(0xFA, 0xF9, 0xF8));
        assert_eq!(theme.highlight, rgb(0xC2, 0x21, 0x33));
        assert_eq!(theme.text(false), rgb(0x1F, 0x23, 0x28));
        assert_eq!(theme.text(true), rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(theme.gloss(true), rgb(0xFF, 0xE9, 0xEB));
        assert_eq!(theme.index(true), rgb(0xFF, 0xE0, 0xE4));
        assert_eq!(theme.corner_radius, 10);
    }

    #[test]
    fn no_skin_keeps_the_builtin_palette() {
        let theme = Theme::new(96, false, default_fonts(), None);
        assert_eq!(theme.background, rgb(0xF8, 0xF8, 0xF8));
        assert_eq!(theme.text(true), theme.text(false));
        assert_eq!(theme.corner_radius, 8);
    }
}
