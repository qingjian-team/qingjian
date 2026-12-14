//! 跨场景的图片填充缓存：使用方每帧重建场景树（换候选、挪高亮），同一张图按同样的参数画在同一位置、同样大小的框里时，
//! 直接拿上一棵树画好的位图，不再逐像素重新采样。舞台在两棵树之间转交，只留最近两次出帧用到的。
//!
//! 键里持有图片本身（按同一份比较）：缓存在时那份图不会释放，换了主题、新图碰巧分到同一地址也不会认错。

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use tiny_skia::Pixmap;

use super::{BoxPaint, Fill, NineSlice, Visual};
use crate::svg_image::SvgImage;

/// 一块画好的图片填充框：左上角在画布里的位置与位图。
#[derive(Clone)]
pub(super) struct MemoImage {
    pub(super) left: i32,

    pub(super) top: i32,

    pub(super) pixmap: Arc<Pixmap>,
}

/// 图片框用的那一份图，按是不是同一份比较。
#[derive(Clone)]
enum Source {
    Pixmap(Arc<Pixmap>),

    Svg(Arc<SvgImage>),
}

impl Source {
    fn address(&self) -> usize {
        match self {
            Self::Pixmap(pixmap) => Arc::as_ptr(pixmap) as usize,
            Self::Svg(image) => Arc::as_ptr(image) as usize,
        }
    }
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Pixmap(a), Self::Pixmap(b)) => Arc::ptr_eq(a, b),
            (Self::Svg(a), Self::Svg(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for Source {}

impl Hash for Source {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.address().hash(state);
    }
}

/// 什么样的图片框：图片本身、填充参数、边框与圆角、盒子在画布里的位置大小、画布大小。
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct ImageKey {
    image: Source,

    params: Vec<u32>,

    rect: [u32; 4],

    canvas: (u32, u32),
}

impl ImageKey {
    /// 图片填充的框才有键；其余画面画起来便宜，不进缓存。
    pub(super) fn of(
        visual: &Visual,
        rect: (f32, f32, f32, f32),
        canvas: (u32, u32),
    ) -> Option<Self> {
        let Visual::Box(BoxPaint {
            fill: Some(fill),
            border,
            radius,
        }) = visual
        else {
            return None;
        };
        let (image, slice, density) = match fill {
            Fill::Image {
                pixmap,
                slice,
                pixels_per_px,
            } => (Source::Pixmap(Arc::clone(pixmap)), slice, *pixels_per_px),
            Fill::Svg {
                image,
                slice,
                px_per_unit,
            } => (Source::Svg(Arc::clone(image)), slice, *px_per_unit),
            _ => return None,
        };
        let mut params = vec![density.to_bits(), radius.to_bits()];
        if let Some(NineSlice { edges, repeat }) = slice {
            params.extend(edges.iter().map(|edge| edge.to_bits()));
            params.push(*repeat as u32);
        }
        if let Some((width, color)) = border {
            params.push(width.to_bits());
            params.push(u32::from_be_bytes([color.r, color.g, color.b, color.a]));
        }
        Some(Self {
            image,
            params,
            rect: [
                rect.0.to_bits(),
                rect.1.to_bits(),
                rect.2.to_bits(),
                rect.3.to_bits(),
            ],
            canvas,
        })
    }
}

#[derive(Default)]
pub(crate) struct ImageMemo {
    /// 画好的框与最后一次用到时的出帧序号。
    entries: HashMap<ImageKey, (MemoImage, u64)>,

    /// 出帧序号，每转交给新的一棵树加一。
    generation: u64,
}

impl ImageMemo {
    /// 交给新的一棵树前调：上一次出帧也没用到的丢掉。
    pub(crate) fn advance(&mut self) {
        self.generation += 1;
        let keep_from = self.generation.saturating_sub(1);
        self.entries.retain(|_, (_, used)| *used >= keep_from);
    }

    pub(super) fn get(&mut self, key: &ImageKey) -> Option<MemoImage> {
        let generation = self.generation;
        self.entries.get_mut(key).map(|(image, used)| {
            *used = generation;
            image.clone()
        })
    }

    pub(super) fn put(&mut self, key: ImageKey, image: MemoImage) {
        self.entries.insert(key, (image, self.generation));
    }
}
