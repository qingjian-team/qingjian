//! 整数像素脏矩形：用于移动端 120Hz 局部重画与零拷贝局部回写（Android Bitmap / iOS IOSurface）。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DirtyRect {
    /// 左上角 x（像素）。
    pub x: u32,

    /// 左上角 y（像素）。
    pub y: u32,

    /// 宽度（像素）；为 0 表示空矩形。
    pub width: u32,

    /// 高度（像素）；为 0 表示空矩形。
    pub height: u32,
}

impl DirtyRect {
    pub const fn empty() -> Self {
        Self {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        }
    }

    pub const fn full(width: u32, height: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    /// 由浮点边界向外取整并裁进 `[0, max_width] × [0, max_height]`。
    pub fn from_bounds(
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
        max_width: u32,
        max_height: u32,
    ) -> Self {
        if right <= left || bottom <= top || max_width == 0 || max_height == 0 {
            return Self::empty();
        }
        let x0 = left.floor().clamp(0.0, max_width as f32) as u32;
        let y0 = top.floor().clamp(0.0, max_height as f32) as u32;
        let x1 = right.ceil().clamp(0.0, max_width as f32) as u32;
        let y1 = bottom.ceil().clamp(0.0, max_height as f32) as u32;
        if x1 <= x0 || y1 <= y0 {
            return Self::empty();
        }
        Self {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }

    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub const fn right(self) -> u32 {
        self.x.saturating_add(self.width)
    }

    pub const fn bottom(self) -> u32 {
        self.y.saturating_add(self.height)
    }

    pub const fn area(self) -> u64 {
        self.width as u64 * self.height as u64
    }

    /// 紧凑 RGBA8 拷贝所需字节数。
    pub const fn byte_len(self) -> usize {
        self.width as usize * self.height as usize * 4
    }

    /// 裁进 `[0, max_width] × [0, max_height]`。
    pub fn clip_to(self, max_width: u32, max_height: u32) -> Self {
        if self.is_empty() || self.x >= max_width || self.y >= max_height {
            return Self::empty();
        }
        let x1 = self.right().min(max_width);
        let y1 = self.bottom().min(max_height);
        Self {
            x: self.x,
            y: self.y,
            width: x1.saturating_sub(self.x),
            height: y1.saturating_sub(self.y),
        }
    }

    /// 两个脏矩形的最小外接矩形；空矩形不参与扩张。
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self {
            x: x0,
            y: y0,
            width: x1 - x0,
            height: y1 - y0,
        }
    }

    /// 是否与另一矩形有正面积重叠。
    pub const fn overlaps(self, other: Self) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

#[cfg(test)]
mod tests {
    use super::DirtyRect;

    #[test]
    fn from_bounds_rounds_outward_and_clamps() {
        let rect = DirtyRect::from_bounds(-3.2, 1.8, 10.1, 25.0, 12, 20);
        assert_eq!(
            rect,
            DirtyRect {
                x: 0,
                y: 1,
                width: 11,
                height: 19,
            }
        );
        assert!(DirtyRect::from_bounds(5.0, 5.0, 5.0, 10.0, 20, 20).is_empty());
        assert!(DirtyRect::from_bounds(25.0, 0.0, 30.0, 10.0, 20, 20).is_empty());
    }

    #[test]
    fn union_and_overlaps_handle_empty_and_disjoint_rects() {
        let a = DirtyRect {
            x: 10,
            y: 20,
            width: 30,
            height: 40,
        };
        let b = DirtyRect {
            x: 35,
            y: 50,
            width: 20,
            height: 25,
        };
        let c = DirtyRect {
            x: 40,
            y: 20,
            width: 10,
            height: 10,
        };
        assert_eq!(DirtyRect::empty().union(a), a);
        assert_eq!(a.union(DirtyRect::empty()), a);
        assert_eq!(
            a.union(b),
            DirtyRect {
                x: 10,
                y: 20,
                width: 45,
                height: 55,
            }
        );
        assert!(a.overlaps(b));
        assert!(!a.overlaps(c));
        assert!(!a.overlaps(DirtyRect::empty()));
    }
}
