//! 屏幕上的矩形。

/// 屏幕上的矩形，y 向下。窗口的矩形只算内容区，不含投影。
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub left: f64,

    pub top: f64,

    pub right: f64,

    pub bottom: f64,
}

impl Rect {
    /// 左上角在 `origin`、宽高为 `size` 的矩形。
    pub const fn new(origin: (f64, f64), size: (f64, f64)) -> Self {
        Self {
            left: origin.0,
            top: origin.1,
            right: origin.0 + size.0,
            bottom: origin.1 + size.1,
        }
    }

    /// 点在矩形里（左、上边算在内，右、下边不算）。
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    /// 整块都在 `outer` 里，贴边也算。
    pub(super) fn fits_in(&self, outer: &Self) -> bool {
        self.left >= outer.left
            && self.top >= outer.top
            && self.right <= outer.right
            && self.bottom <= outer.bottom
    }

    /// 有重叠的面积；只是边挨着边不算。
    pub(super) fn overlaps(&self, other: &Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
}

#[cfg(windows)]
mod convert {
    use windows::Win32::Foundation::RECT;

    use super::Rect;

    impl From<RECT> for Rect {
        fn from(rect: RECT) -> Self {
            Self {
                left: rect.left.into(),
                top: rect.top.into(),
                right: rect.right.into(),
                bottom: rect.bottom.into(),
            }
        }
    }

    impl Rect {
        /// 左上角的物理像素坐标。
        pub fn origin_px(&self) -> (i32, i32) {
            (self.left as i32, self.top as i32)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_the_near_edges_but_not_the_far_ones() {
        let rect = Rect::new((-200.0, -300.0), (160.0, 120.0));
        assert!(rect.contains(-200.0, -300.0));
        assert!(rect.contains(-40.1, -180.1));
        assert!(!rect.contains(-200.1, -300.0));
        assert!(!rect.contains(-40.0, -200.0));
        assert!(!rect.contains(-100.0, -180.0));
    }
}
