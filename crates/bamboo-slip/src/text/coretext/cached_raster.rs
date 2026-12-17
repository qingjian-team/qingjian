//! 栅格缓存里的一条：位图与基线、宽度。

use tiny_skia::Pixmap;

pub(in crate::text::coretext) struct CachedRaster {
    pub(in crate::text::coretext) pad_x: f32,

    pub(in crate::text::coretext) pad_y: f32,

    pub(in crate::text::coretext) ascent: f32,

    pub(in crate::text::coretext) descent: f32,

    pub(in crate::text::coretext) advance: f32,

    pub(in crate::text::coretext) pixmap: Pixmap,
}
