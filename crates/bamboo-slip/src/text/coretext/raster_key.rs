//! 栅格缓存的键。

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(in crate::text::coretext) struct RasterKey {
    pub(in crate::text::coretext) text: String,

    pub(in crate::text::coretext) family: Option<String>,

    pub(in crate::text::coretext) size_tenths: u32,

    pub(in crate::text::coretext) weight: u16,

    pub(in crate::text::coretext) italic: bool,

    pub(in crate::text::coretext) rgba: [u8; 4],
}
