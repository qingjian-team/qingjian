//! 设置里选的字体：候选、拼音、译文、序号各一个，候选与译文里的拉丁字母与数字还能再单独选。

/// 六处的字族名，空串为跟随：候选字跟随主题；候选英文、拼音、译文、序号跟随候选字；
/// 译文英文在译文选了字体时跟随译文，否则与候选英文一样。
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct UserFonts {
    pub candidate: String,

    pub candidate_latin: String,

    pub preedit: String,

    pub annotation: String,

    pub annotation_latin: String,

    pub index: String,
}
