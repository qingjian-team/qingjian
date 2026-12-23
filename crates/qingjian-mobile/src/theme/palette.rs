//! 移动端键盘、候选条与弹起气泡配色：从 [`Theme`] 推导，避免在壳里硬编码颜色。

use std::path::Path;

use bamboo_slip::Color;
use qingjian_render::{KeyboardColors, Theme};

/// 缺省键帽圆角（逻辑点，与 Android `KeyboardMetrics` 保持一致）。
const DEFAULT_KEY_RADIUS_PT: f32 = 7.0;

/// 缺省气泡与工具栏卡片圆角（逻辑点）。
const DEFAULT_PANEL_RADIUS_PT: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MobilePalette {
    /// 当前是否深色键面（按主题实际表面亮度判定，支持锁定浅/深色的主题）。
    pub dark: bool,

    /// 键盘底板颜色。
    pub board: Color,

    /// 候选条底色。
    pub strip_bg: Color,

    /// 候选条底部分隔线颜色。
    pub strip_border: Color,

    /// 普通字母与数字键面颜色。
    pub key: Color,

    /// 功能键面颜色（Shift、退格、切换、中英等）。
    pub function_key: Color,

    /// 按下态与首选候选高亮色。
    pub pressed: Color,

    /// `pressed` 底色上的字。
    pub on_pressed: Color,

    /// `pressed` 底色上的小字（译词、角标）。
    pub on_pressed_gloss: Color,

    /// 回车键与品牌强调色。
    pub brand: Color,

    /// 品牌色底上的前景文字颜色。
    pub on_brand: Color,

    /// 键帽底部 1pt 扁平压痕阴影颜色（禁用实时高斯模糊）。
    pub shadow: Color,

    /// 主文字颜色（键面主标、候选词）。
    pub text: Color,

    /// 次级文字颜色（候选释义、九宫格副标）。
    pub gloss: Color,

    /// 弱化文字颜色（字母键右上角标、提示字）。
    pub faint: Color,

    /// 生词标注颜色。
    pub fresh: Color,

    /// 云联想标注颜色。
    pub cloud: Color,

    /// 按下气泡背景色。
    pub popup_bg: Color,

    /// 按下气泡描边色。
    pub popup_border: Color,

    /// 键帽圆角（逻辑点）。
    pub key_radius_pt: f32,

    /// 气泡与浮层圆角（逻辑点）。
    pub panel_radius_pt: f32,

    /// 文字栅格覆盖率 gamma（对齐 CoreText 笔画观感）。
    pub text_gamma: f32,
}

impl MobilePalette {
    /// 按主题名（优先内置，再尝试从 `user_dir/themes/<id>` 加载自定义 `.qjt` 解包主题）推导移动端配色。
    pub fn from_theme_id_in_dir(theme_id: &str, dark: bool, user_dir: Option<&Path>) -> Self {
        if let Some(builtin) = Theme::builtin(theme_id, dark) {
            return Self::from_theme(&builtin);
        }
        if let Some(dir) = user_dir {
            let custom_dir = dir.join("themes").join(theme_id);
            if custom_dir.is_dir() {
                match Theme::from_dir(&custom_dir, dark) {
                    Ok(theme) => return Self::from_theme(&theme),
                    Err(error) => {
                        tracing::warn!(%error, id = theme_id, "custom theme failed to load, using the default theme");
                    }
                }
            }
        }
        let fallback = if dark { Theme::dark() } else { Theme::light() };
        Self::from_theme(&fallback)
    }

    /// 按主题名（内置 id，缺省回退青简默认主题）与深浅模式推导移动端配色。
    pub fn from_theme_id(theme_id: &str, dark: bool) -> Self {
        Self::from_theme_id_in_dir(theme_id, dark, None)
    }

    /// 从任意已加载的 [`Theme`] 推导移动端配色。
    pub fn from_theme(theme: &Theme) -> Self {
        let colors = KeyboardColors::of(theme);
        // 组句态候选条底色直接对齐主题表面色（Android `CandidateStrip.background`）
        let strip_bg = colors.key;
        let strip_border = colors.faint;
        let popup_bg = colors.key;
        let popup_border = Color::rgba(colors.brand.r, colors.brand.g, colors.brand.b, 168);

        Self {
            dark: colors.dark,
            board: colors.board,
            strip_bg,
            strip_border,
            key: colors.key,
            function_key: colors.function_key,
            pressed: colors.pressed,
            on_pressed: colors.on_pressed,
            on_pressed_gloss: colors.on_pressed_gloss,
            brand: colors.brand,
            on_brand: colors.on_brand,
            shadow: colors.shadow,
            text: colors.text,
            gloss: colors.gloss,
            faint: colors.faint,
            fresh: colors.fresh,
            cloud: colors.cloud,
            popup_bg,
            popup_border,
            key_radius_pt: colors.touch_key_radius.unwrap_or(DEFAULT_KEY_RADIUS_PT),
            panel_radius_pt: colors.touch_radius.unwrap_or(DEFAULT_PANEL_RADIUS_PT),
            text_gamma: if colors.dark { 0.78 } else { 0.85 },
        }
    }
}
