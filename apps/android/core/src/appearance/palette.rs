//! 交给壳的键盘配色（JSON 过 JNI），颜色是 Android 的 ARGB 整数。

use qingjian_render::{KeyboardColors, Theme};
use serde::Serialize;

use super::argb;

/// 字段同 [`KeyboardColors`]；壳的 `Palette` 照着读。
#[derive(Debug, Serialize)]
pub struct KeyboardPalette {
    /// 键面是深色：候选条按深色画，图标与气泡跟着用深色那一套。
    pub dark: bool,

    pub board: u32,

    pub key: u32,

    pub function_key: u32,

    pub pressed: u32,

    pub brand: u32,

    pub on_brand: u32,

    /// 压在 `pressed` 底色上的字（见 `KeyboardColors::on_accent`）。
    pub on_accent: u32,

    pub shadow: u32,

    pub text: u32,

    pub gloss: u32,

    pub faint: u32,

    pub fresh: u32,

    pub cloud: u32,

    /// 键的圆角（点）；`null` 时 Kotlin 用自己的缺省。
    pub key_radius: Option<f32>,

    /// 工具栏卡片与长按气泡的圆角（点）；`null` 时 Kotlin 用自己的缺省。
    pub radius: Option<f32>,
}

impl KeyboardPalette {
    pub fn new(theme: &Theme) -> Self {
        let colors = KeyboardColors::of(theme);
        Self {
            dark: colors.dark,
            board: argb(colors.board),
            key: argb(colors.key),
            function_key: argb(colors.function_key),
            pressed: argb(colors.pressed),
            brand: argb(colors.brand),
            on_brand: argb(colors.on_brand),
            on_accent: argb(colors.on_accent),
            shadow: argb(colors.shadow),
            text: argb(colors.text),
            gloss: argb(colors.gloss),
            faint: argb(colors.faint),
            fresh: argb(colors.fresh),
            cloud: argb(colors.cloud),
            key_radius: colors.touch_key_radius,
            radius: colors.touch_radius,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qingjian_render::Theme;

    /// 方角主题（墨岩）的面板圆角必须原样传到壳：Kotlin 那边 `Ink.corner()` 就是按
    /// `palette.boardRadius == 0` 把所有面板抹成直角的。
    #[test]
    fn square_theme_reaches_the_palette() {
        let slate = Theme::builtin("slate", true).expect("内置主题里有墨岩");
        let palette = KeyboardPalette::new(&slate);
        assert_eq!(palette.radius, Some(0.0), "工具栏卡片与长按气泡的圆角");
        assert_eq!(palette.key_radius, Some(0.0), "按键的圆角");
    }

    /// 圆角主题不受影响：缺省值仍是 `None`，壳用自己的缺省。
    /// 压在 accent 底色上的字必须和底色拉得开：浅色主题的 accent 是深色，
    /// 若沿用普通文字色就是深底深字（「默认」胶囊、按下的键帽都是这个毛病）。
    #[test]
    fn on_accent_contrasts_with_the_accent_fill() {
        fn relative_luminance(argb: u32) -> f32 {
            let channel = |shift: u32| {
                let value = ((argb >> shift) & 0xff) as f32 / 255.0;
                if value <= 0.03928 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        }
        fn contrast(a: u32, b: u32) -> f32 {
            let (x, y) = (relative_luminance(a), relative_luminance(b));
            let (hi, lo) = if x > y { (x, y) } else { (y, x) };
            (hi + 0.05) / (lo + 0.05)
        }

        for (id, dark) in [
            ("slate", false),
            ("slate", true),
            ("qingjian", false),
            ("qingjian", true),
        ] {
            let theme = Theme::builtin(id, dark).expect("内置主题");
            let palette = KeyboardPalette::new(&theme);
            let ratio = contrast(palette.on_accent, palette.pressed);
            assert!(
                ratio >= 3.0,
                "{id}(dark={dark}) 的 on_accent 与 accent 对比度只有 {ratio:.2}:1",
            );
        }
    }

    #[test]
    fn rounded_theme_keeps_the_shell_default() {
        let qingjian = Theme::builtin("qingjian", true).expect("内置主题里有青简");
        let palette = KeyboardPalette::new(&qingjian);
        assert!(palette.radius.is_none_or(|radius| radius > 0.0));
    }
}
