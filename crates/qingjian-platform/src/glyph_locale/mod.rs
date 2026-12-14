//! 显示面上的汉字用哪个地区的字形（交给渲染器的 locale）。候选窗、状态条、符号面板、键位提示跟着用户正在打的文字走（[`TypedText`]），
//! 不跟界面语言：界面是越南语、德语的人打的仍是中文。右键菜单、设置程序这类界面文字跟界面语言走（[`ui_glyph_locale`]）。

mod typed_text;

pub use typed_text::TypedText;

/// 当前界面语言（宿主进程设的 `bamboo_slip_i18n::locale()`）对应的字形 locale。
pub fn ui_glyph_locale() -> &'static str {
    for_ui_language(bamboo_slip_i18n::locale())
}

/// 繁体中文界面用台湾字形，日韩界面用本国字形，其余用简体。
fn for_ui_language(ui_language: &str) -> &'static str {
    match ui_language {
        l if l.starts_with("zh-Hant") => "zh-TW",
        l if l.starts_with("ja") => "ja",
        l if l.starts_with("ko") => "ko",
        _ => "zh-CN",
    }
}

#[cfg(test)]
mod tests {
    use qingjian_core::TraditionalVariant;

    use super::{TypedText, for_ui_language};

    #[test]
    fn typed_text_picks_glyph_locale() {
        assert_eq!(
            TypedText::Chinese(TraditionalVariant::Off).glyph_locale(),
            "zh-CN"
        );
        assert_eq!(
            TypedText::Chinese(TraditionalVariant::Taiwan).glyph_locale(),
            "zh-TW"
        );
        assert_eq!(
            TypedText::Chinese(TraditionalVariant::Hongkong).glyph_locale(),
            "zh-HK"
        );
        assert_eq!(
            TypedText::Chinese(TraditionalVariant::Standard).glyph_locale(),
            "zh-TW"
        );
        assert_eq!(TypedText::Japanese.glyph_locale(), "ja");
        assert_eq!(TypedText::Korean.glyph_locale(), "ko");
    }

    #[test]
    fn ui_language_picks_glyph_locale() {
        assert_eq!(for_ui_language("zh-Hans"), "zh-CN");
        assert_eq!(for_ui_language("zh-Hant"), "zh-TW");
        assert_eq!(for_ui_language("vi"), "zh-CN");
        assert_eq!(for_ui_language("ja"), "ja");
    }
}
