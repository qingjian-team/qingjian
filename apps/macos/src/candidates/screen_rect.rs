//! 屏幕坐标与 [`Rect`] 互换：AppKit 左下为原点、y 向上，[`Rect`] 的 y 向下，换的时候 y 取负。

use objc2_foundation::{NSPoint, NSRect, NSSize};
use qingjian_platform::placement::Rect;

pub(super) fn from_ns(rect: NSRect) -> Rect {
    Rect::new(
        (rect.origin.x, -(rect.origin.y + rect.size.height)),
        (rect.size.width, rect.size.height),
    )
}

pub(super) fn to_ns(rect: Rect) -> NSRect {
    NSRect::new(
        NSPoint::new(rect.left, -rect.bottom),
        NSSize::new(rect.right - rect.left, rect.bottom - rect.top),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flips_y_and_back() {
        let ns = NSRect::new(NSPoint::new(300.0, 500.0), NSSize::new(20.0, 40.0));
        let rect = from_ns(ns);
        assert_eq!((rect.left, rect.top), (300.0, -540.0));
        assert_eq!(to_ns(rect), ns);
    }
}
