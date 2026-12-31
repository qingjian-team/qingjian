//! 候选窗口里能单独选字体的几处，各按主题记住（`[<分节>] <主题 id> = "<字族名>"`）。

use super::Config;

/// 一处可以单独选的字体。空串或没写就是跟随，见各项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontSlot {
    /// 候选字；跟随主题。
    Candidate,

    /// 候选里的英文字母与数字；跟随候选字的字体。
    CandidateLatin,

    /// 拼音行；跟随候选字的字体。
    Preedit,

    /// 译文；跟随候选字的字体。
    Annotation,

    /// 译文里的英文字母与数字；译文选了字体就跟随它，没选就与候选里的英文一样。
    AnnotationLatin,

    /// 序号与页码；跟随候选字的字体。
    Index,
}

impl FontSlot {
    pub const ALL: [Self; 6] = [
        Self::Candidate,
        Self::CandidateLatin,
        Self::Preedit,
        Self::Annotation,
        Self::AnnotationLatin,
        Self::Index,
    ];

    /// 配置文件里的分节名。
    pub const fn section(self) -> &'static str {
        match self {
            Self::Candidate => "theme_fonts",
            Self::CandidateLatin => "theme_latin_fonts",
            Self::Preedit => "theme_preedit_fonts",
            Self::Annotation => "theme_annotation_fonts",
            Self::AnnotationLatin => "theme_annotation_latin_fonts",
            Self::Index => "theme_index_fonts",
        }
    }
}

impl Config {
    /// 当前主题在 `slot` 这一处选的字族名；空串表示跟随（见 [`FontSlot`]）。
    pub fn active_font(&self, slot: FontSlot) -> &str {
        self.font_for_theme(self.general.theme_id(), slot)
    }

    /// 指定主题在 `slot` 这一处选的字族名。
    ///
    /// 候选字优先取 `[theme_fonts]` 里这个主题自己的记录（显式写 `""` 也算命中，不再吃旧全局值）；
    /// 未记时回退到旧版 `[general] font`，等用户在设置里切主题或改字体时再自动迁到原主题名下。
    pub fn font_for_theme(&self, theme_id: &str, slot: FontSlot) -> &str {
        let fonts = match slot {
            FontSlot::Candidate => &self.theme_fonts,
            FontSlot::CandidateLatin => &self.theme_latin_fonts,
            FontSlot::Preedit => &self.theme_preedit_fonts,
            FontSlot::Annotation => &self.theme_annotation_fonts,
            FontSlot::AnnotationLatin => &self.theme_annotation_latin_fonts,
            FontSlot::Index => &self.theme_index_fonts,
        };
        match fonts.get(theme_id) {
            Some(font) => font.trim(),
            None if slot == FontSlot::Candidate => self.general.font.trim(),
            None => "",
        }
    }
}
