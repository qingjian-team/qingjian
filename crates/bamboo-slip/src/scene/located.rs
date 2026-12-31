//! 布局之后的一个节点：在根节点坐标里的盒子，以及上级裁剪留给它的可见范围。

use taffy::NodeId;

/// 左、上、宽、高（像素）。
pub type Rect = (f32, f32, f32, f32);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Located {
    pub node: NodeId,

    pub rect: Rect,

    /// 上级裁剪区的交集；`None` 为没有上级裁剪。
    pub clip: Option<Rect>,
}

impl Located {
    /// Send only the visible part to Windows; offscreen rows can overlap the caption.
    #[cfg(any(all(feature = "host", target_os = "windows"), test))]
    pub(crate) fn visible_hit_rect(&self) -> Rect {
        self.clip.map_or(self.rect, |clip| intersect(self.rect, clip))
    }

    /// `(x, y)` 落在盒子里，并且没被上级裁掉。
    pub fn contains(&self, x: f32, y: f32) -> bool {
        inside(self.rect, x, y) && self.clip.is_none_or(|clip| inside(clip, x, y))
    }
}

fn inside((left, top, width, height): Rect, x: f32, y: f32) -> bool {
    x >= left && x < left + width && y >= top && y < top + height
}

/// 两个矩形的交集（可能宽高为 0）。
pub fn intersect(a: Rect, b: Rect) -> Rect {
    let left = a.0.max(b.0);
    let top = a.1.max(b.1);
    let right = (a.0 + a.2).min(b.0 + b.2);
    let bottom = (a.1 + a.3).min(b.1 + b.3);
    (left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

#[cfg(test)]
mod caption_clip_tests {
    use super::*;

    #[test]
    fn caption_ignores_scrolled_rows_but_keeps_visible_controls() {
        for clip in [None, Some((300.0, 48.0, 700.0, 640.0))] {
            for top in [-80.0, -10.0, 0.0, 15.0, 48.0, 670.0, 690.0] {
                let row = Located {
                    node: NodeId::from(0u64),
                    rect: (300.0, top, 700.0, 54.0),
                    clip,
                };
                for y in [0.0, 15.0, 47.0, 48.0, 55.0, 687.0, 688.0] {
                    for x in [299.0, 300.0, 957.0, 1000.0] {
                        assert_eq!(inside(row.visible_hit_rect(), x, y), row.contains(x, y));
                    }
                }
            }
        }
    }
}
