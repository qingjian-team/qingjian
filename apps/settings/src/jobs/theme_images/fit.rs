//! 把位图等比缩到放得进的大小。

use std::sync::Arc;

use bamboo_slip::tiny_skia::{FilterQuality, PixmapPaint, Transform};
use qingjian_render::Pixmap;

/// 等比缩小；本来就放得下的原样返回，不放大。
pub(super) fn fit(pixmap: &Arc<Pixmap>, (width, height): (f32, f32)) -> Arc<Pixmap> {
    let ratio = (width / pixmap.width() as f32).min(height / pixmap.height() as f32);
    if ratio >= 1.0 || ratio <= 0.0 {
        return Arc::clone(pixmap);
    }
    let target = |side: u32| ((side as f32 * ratio).round() as u32).max(1);
    let (width, height) = (target(pixmap.width()), target(pixmap.height()));
    // 双线性一次只看相邻四个像素，缩过一半会漏掉细线：先一半一半地缩，最后一步再到位
    let mut current = Arc::clone(pixmap);
    while current.width() > width * 2 && current.height() > height * 2 {
        match resize(&current, current.width() / 2, current.height() / 2) {
            Some(half) => current = Arc::new(half),
            None => return current,
        }
    }
    resize(&current, width, height).map_or(current, Arc::new)
}

fn resize(source: &Pixmap, width: u32, height: u32) -> Option<Pixmap> {
    let mut out = Pixmap::new(width, height)?;
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    let scale = Transform::from_scale(
        width as f32 / source.width() as f32,
        height as f32 / source.height() as f32,
    );
    out.draw_pixmap(0, 0, source.as_ref(), &paint, scale, None);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrinks_proportionally_and_never_enlarges() {
        let source = Arc::new(Pixmap::new(1000, 400).unwrap());
        let small = fit(&source, (200.0, 200.0));
        assert_eq!((small.width(), small.height()), (200, 80));
        let same = fit(&source, (4000.0, 4000.0));
        assert!(Arc::ptr_eq(&same, &source));
    }
}
