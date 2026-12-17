//! 测量缓存的键。

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(in crate::text::coretext) struct MetricsKey {
    pub(in crate::text::coretext) text: String,

    pub(in crate::text::coretext) family: Option<String>,

    pub(in crate::text::coretext) size_tenths: u32,

    pub(in crate::text::coretext) line_height_tenths: u32,

    pub(in crate::text::coretext) weight: u16,

    pub(in crate::text::coretext) italic: bool,
}
