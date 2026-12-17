//! 字体缓存的键。

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(in crate::text::coretext) struct FontKey {
    pub(in crate::text::coretext) family: Option<String>,

    pub(in crate::text::coretext) size_tenths: u32,

    pub(in crate::text::coretext) weight: u16,

    pub(in crate::text::coretext) italic: bool,
}
