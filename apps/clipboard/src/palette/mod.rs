//! 面板配色：控件与窗口用 bamboo-slip 的 Fluent 预设，这里只放剪贴板自己的类型色与代码高亮色。

mod code_colors;

use bamboo_slip::{Accent, Color, WidgetColors};
use qingjian_clipboard::ClipKind;

use code_colors::CodeColors;

/// 亚克力上那层主题色的不透明度。
const ACRYLIC_TINT: u8 = 200;

pub struct Palette {
    pub widgets: WidgetColors,

    pub window: Color,

    pub code: CodeColors,
}

impl Palette {
    /// 按青简主题的配色与圆角来做界面：剪贴板跟键盘用同一套主题（`--theme-id` 传进来）。
    ///
    /// 取的是主题 `variables` 里的那几项：正文、次要文字、强调色、卡片底、分隔线、按下态。
    /// 主题没写某一项时退回 Fluent 对应位置的取值，不至于出现没颜色的控件。
    pub fn from_theme(theme: &qingjian_render::Theme, dark: bool, acrylic: bool) -> Self {
        let fluent = WidgetColors::fluent(dark, Accent::FLUENT_BLUE);
        let color = |name: &str, fallback: Color| theme.variable(name).unwrap_or(fallback);
        let surface = color("surface", fluent.surface);
        let accent = color("accent", fluent.accent);
        let on_accent = color("hl_text", fluent.on_accent);
        let widgets = WidgetColors {
            text: color("text", fluent.text),
            secondary: color("gloss", fluent.secondary),
            accent,
            on_accent,
            well: color("dim", fluent.well),
            well_hover: color("key", fluent.well_hover),
            chip: surface,
            chip_text: color("text", fluent.chip_text),
            surface,
            popup: surface,
            line: color("edge", fluent.line),
            hover: color("key", fluent.hover),
            pressed: color("dim", fluent.pressed),
            selected: accent,
            selected_text: on_accent,
            ..fluent
        };
        let window = WidgetColors::fluent_backdrop(dark);
        Self {
            widgets,
            window: if acrylic {
                Color {
                    a: ACRYLIC_TINT,
                    ..surface
                }
            } else {
                surface
            },
            code: Self::code_colors(dark),
        }
    }

    fn code_colors(dark: bool) -> CodeColors {
        if dark {
            CodeColors {
                keyword: Color::rgb(0xC5, 0x8A, 0xF9),
                string: Color::rgb(0x8F, 0xCB, 0x9B),
                comment: Color::rgb(0x9A, 0x9A, 0x9A),
                number: Color::rgb(0xE8, 0xA8, 0x70),
            }
        } else {
            CodeColors {
                keyword: Color::rgb(0x77, 0x3A, 0xB5),
                string: Color::rgb(0x0F, 0x7B, 0x0F),
                comment: Color::rgb(0x6E, 0x6E, 0x6E),
                number: Color::rgb(0xA8, 0x54, 0x12),
            }
        }
    }

    /// `acrylic`：窗口背后有系统材质，底色压一层半透明的主题色，透出模糊又不随壁纸发灰。
    pub fn new(dark: bool, accent: Accent, acrylic: bool) -> Self {
        let window = WidgetColors::fluent_backdrop(dark);
        Self {
            widgets: WidgetColors::fluent(dark, accent),
            window: if acrylic {
                Color {
                    a: ACRYLIC_TINT,
                    ..window
                }
            } else {
                window
            },
            code: Self::code_colors(dark),
        }
    }
}

/// 卡片标题栏的颜色，上面放白字：饱和度压低，深色外观再压暗一档，不抢内容。
pub fn kind_color(kind: ClipKind, dark: bool) -> Color {
    match (kind, dark) {
        (ClipKind::Text, false) => Color::rgb(0x3F, 0x6F, 0x52),
        (ClipKind::Text, true) => Color::rgb(0x2F, 0x52, 0x40),
        (ClipKind::Rich, false) => Color::rgb(0x2F, 0x70, 0x72),
        (ClipKind::Rich, true) => Color::rgb(0x27, 0x51, 0x4F),
        (ClipKind::Code, false) => Color::rgb(0x5D, 0x5A, 0x96),
        (ClipKind::Code, true) => Color::rgb(0x45, 0x43, 0x70),
        (ClipKind::Image, false) => Color::rgb(0x96, 0x60, 0x3A),
        (ClipKind::Image, true) => Color::rgb(0x6B, 0x4A, 0x2F),
        (ClipKind::Files, false) => Color::rgb(0x3D, 0x6A, 0x99),
        (ClipKind::Files, true) => Color::rgb(0x2F, 0x4E, 0x6E),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 按主题取色：卡片底、正文、强调色都要跟主题 `variables` 一致，
    /// 而不是 Fluent 自己那套（否则切了主题剪贴板还是原色）。
    #[test]
    fn palette_follows_the_theme_variables() {
        let theme = qingjian_render::Theme::builtin("slate", false).expect("墨岩是内置主题");
        let palette = Palette::from_theme(&theme, false, false);
        for (name, got) in [
            ("surface", palette.widgets.surface),
            ("text", palette.widgets.text),
            ("accent", palette.widgets.accent),
            ("gloss", palette.widgets.secondary),
        ] {
            let want = theme.variable(name).expect("主题应当定义了这一项");
            assert_eq!(got, want, "{name} 没跟主题走");
        }
    }

    /// 方角主题的窗口圆角是 0，圆角主题大于 0 —— 剪贴板窗口照这个来。
    #[test]
    fn square_themes_have_no_window_radius() {
        let square = qingjian_render::Theme::builtin("slate", false).unwrap();
        let round = qingjian_render::Theme::builtin("qingjian", false).unwrap();
        assert_eq!(square.window_radius(), 0.0);
        assert!(round.window_radius() > 0.0, "{}", round.window_radius());
    }
}
