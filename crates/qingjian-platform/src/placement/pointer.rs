//! 右键菜单贴着鼠标放。

use super::Rect;

/// 左上角贴着鼠标 `at`；右边、下面超出 `screen` 时往左、往上翻。
pub fn at_pointer(at: (f64, f64), size: (f64, f64), screen: Rect) -> Rect {
    let flip = |start: f64, length: f64, limit: f64| {
        if start + length > limit {
            start - length
        } else {
            start
        }
    };
    let origin = (
        flip(at.0, size.0, screen.right),
        flip(at.1, size.1, screen.bottom),
    );
    Rect::new(origin, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_at_the_pointer_and_flips_at_the_far_edges() {
        let screen = Rect::new((-1440.0, -900.0), (1440.0, 900.0));
        let size = (160.0, 120.0);
        let menu = at_pointer((-500.0, -500.0), size, screen);
        assert_eq!((menu.left, menu.top), (-500.0, -500.0));
        let menu = at_pointer((-10.0, -20.0), size, screen);
        assert_eq!((menu.right, menu.bottom), (-10.0, -20.0));
    }
}
