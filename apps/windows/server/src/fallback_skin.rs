//! 从主题解析出给 TSF 进程内候选窗用的回退配色（系统界面宿主里 Server 窗会被盖住）。
//!
//! 主题的语义变量名与 `docs/design/theme.md` 一致：`surface` / `edge` / `text` / `gloss` / `faint` /
//! `fresh` / `cloud` / `accent`，高亮行用 `hl_*`。没有这些变量的旧主题按内置的浅深配色补齐；
//! 带 alpha 的颜色叠到对应的不透明底色上（GDI 画不出半透明）。

use qingjian_platform::protocol::{CandidatePalette, CandidateSkin};
use qingjian_platform::{CandidateRenderer, FontSize};
use qingjian_render::{Color, TextSizes, Theme, ThemeLibrary};

/// 没有主题变量时沿用的内置配色（与 TSF 回退窗原有的两套一致）。
#[derive(Clone, Copy)]
struct Defaults {
    background: u32,
    border: u32,
    text: u32,
    gloss: u32,
    pos: u32,
    fresh: u32,
    cloud: u32,
    highlight: u32,
}

const LIGHT: Defaults = Defaults {
    background: 0xf8f8f8,
    border: 0xd8d8dd,
    text: 0x1d1d1f,
    gloss: 0x6b6b70,
    pos: 0xa0a0a6,
    fresh: 0xff9500,
    cloud: 0x30b0c7,
    highlight: 0xcfe4f9,
};

const DARK: Defaults = Defaults {
    background: 0x2a2a2c,
    border: 0x3c3c40,
    text: 0xf5f5f7,
    gloss: 0xaeaeb2,
    pos: 0x8e8e93,
    fresh: 0xff9f0a,
    cloud: 0x40c8e0,
    highlight: 0x2f4d72,
};

/// 交给 TSF 候选窗的外观；`renderer = "system"` 时返回 `None`，沿用 DLL 自己的系统配色。
pub(crate) fn resolve(
    renderer: CandidateRenderer,
    theme_id: &str,
    font: &str,
    font_sizes: (FontSize, FontSize),
    weight: Option<u16>,
) -> Option<CandidateSkin> {
    if renderer != CandidateRenderer::Qingjian {
        return None;
    }
    let themes = ThemeLibrary::load(qingjian_platform::dirs::themes_dir().as_deref());
    let base = themes
        .resolve(theme_id, false)
        .with_text_sizes(TextSizes {
            candidate: font_sizes.0.get(),
            annotation: font_sizes.1.get(),
        })
        .with_candidate_weight(weight)
        .with_user_font(!font.is_empty());
    let font_family = if font.is_empty() {
        theme_font_family(&base)
    } else {
        available_family(font).then(|| font.to_owned())
    };
    let corner_radius = base.window_radius().round().clamp(0.0, 64.0) as u16;
    Some(CandidateSkin {
        light: palette(&base, false),
        dark: palette(&base.with_dark(true), true),
        corner_radius,
        font_family,
    })
}

fn theme_font_family(theme: &Theme) -> Option<String> {
    theme
        .font_families()
        .into_iter()
        .find(|name| name != "system" && available_family(name))
}

fn available_family(name: &str) -> bool {
    #[cfg(windows)]
    {
        !qingjian_render::system_fonts::family_files(name).is_empty()
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        true
    }
}

fn palette(theme: &Theme, dark: bool) -> CandidatePalette {
    let defaults = if dark { DARK } else { LIGHT };
    let base = if dark { 0x202020 } else { 0xffffff };
    let background = theme
        .variable("surface")
        .map_or(defaults.background, |color| over(color, base));
    let text = variable(theme, "text", background).unwrap_or(defaults.text);
    let gloss = variable(theme, "gloss", background).unwrap_or(defaults.gloss);
    let pos = variable(theme, "faint", background).unwrap_or(defaults.pos);
    let index = pos;
    let fresh = variable(theme, "fresh", background).unwrap_or(defaults.fresh);
    let cloud = variable(theme, "cloud", background).unwrap_or(defaults.cloud);
    let highlight = theme
        .variable("accent")
        .map_or(defaults.highlight, |color| over(color, background));
    let border = variable(theme, "edge", background).unwrap_or(defaults.border);
    CandidatePalette {
        background,
        border,
        text,
        gloss,
        pos,
        index,
        fresh,
        cloud,
        highlight,
        highlight_text: highlighted(theme, "hl_text", highlight).unwrap_or(text),
        highlight_gloss: highlighted(theme, "hl_gloss", highlight).unwrap_or(gloss),
        highlight_pos: highlighted(theme, "hl_faint", highlight).unwrap_or(pos),
        highlight_index: highlighted(theme, "hl_faint", highlight).unwrap_or(index),
        highlight_fresh: highlighted(theme, "hl_fresh", highlight).unwrap_or(fresh),
        highlight_cloud: highlighted(theme, "hl_cloud", highlight).unwrap_or(cloud),
    }
}

/// 取一个变量并把它叠到 `background` 上。
fn variable(theme: &Theme, name: &str, background: u32) -> Option<u32> {
    theme.variable(name).map(|color| over(color, background))
}

/// 取高亮行专用的颜色；没有这个变量的主题沿用普通行的颜色。
fn highlighted(theme: &Theme, name: &str, highlight: u32) -> Option<u32> {
    theme.variable(name).map(|color| over(color, highlight))
}

/// 把带 alpha 的前景色叠到不透明底色上，返回 `0xRRGGBB`。
fn over(color: Color, background: u32) -> u32 {
    if color.a == 255 {
        return rgb(color.r, color.g, color.b);
    }
    let blend = |front: u8, back: u8| -> u32 {
        let alpha = u32::from(color.a);
        (u32::from(front) * alpha + u32::from(back) * (255 - alpha) + 127) / 255
    };
    let r = blend(color.r, channel(background, 16));
    let g = blend(color.g, channel(background, 8));
    let b = blend(color.b, channel(background, 0));
    (r << 16) | (g << 8) | b
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

fn channel(value: u32, shift: u32) -> u8 {
    ((value >> shift) & 0xff) as u8
}

#[cfg(test)]
mod tests {
    use qingjian_render::Color;

    use super::{LIGHT, over, resolve};
    use qingjian_platform::protocol::CandidateSkin;
    use qingjian_platform::{CandidateRenderer, FontSize};

    #[test]
    fn opaque_color_ignores_background() {
        assert_eq!(over(Color::rgb(0x12, 0x34, 0x56), 0xffffff), 0x123456);
    }

    #[test]
    fn translucent_color_is_composited_over_background() {
        assert_eq!(over(Color::rgba(0, 0, 0, 128), 0xffffff), 0x7f7f7f);
        assert_eq!(over(Color::rgba(255, 255, 255, 0), 0x123456), 0x123456);
    }

    #[test]
    fn built_in_theme_resolves_to_a_light_and_dark_skin() {
        let skin: CandidateSkin = resolve(
            CandidateRenderer::Qingjian,
            "qingjian",
            "",
            (FontSize::default(), FontSize::default()),
            None,
        )
        .expect("qingjian renderer should produce a skin");
        assert_ne!(skin.light.background, skin.dark.background);
        assert_eq!(skin.corner_radius, 8);
        assert!(skin.font_family.is_none() || skin.font_family.as_deref() != Some("system"));
    }

    #[test]
    fn system_renderer_keeps_dll_palette() {
        let skin = resolve(
            CandidateRenderer::System,
            "qingjian",
            "",
            (FontSize::default(), FontSize::default()),
            None,
        );
        assert!(skin.is_none());
    }

    #[test]
    fn unknown_theme_falls_back_to_the_default_builtin() {
        let skin = resolve(
            CandidateRenderer::Qingjian,
            "no-such-theme",
            "",
            (FontSize::default(), FontSize::default()),
            None,
        )
        .expect("unknown theme should fall back to the default built-in");
        assert_ne!(skin.light.background, skin.dark.background);
        assert!(skin.light.background != LIGHT.background || skin.light.gloss != LIGHT.gloss);
    }
}
