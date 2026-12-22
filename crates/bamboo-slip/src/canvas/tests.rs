//! 画布原语的像素级测试。

use super::*;

#[test]
fn blends_source_over_and_clips_to_bounds() {
    let mut canvas = Canvas::new(2, 1).unwrap();
    canvas.fill_rect(0.0, 0.0, 2.0, 1.0, Color::rgb(0, 0, 255));
    canvas.blend_mask(0, 0, 1, 1, &[255], Color::rgb(255, 0, 0));
    canvas.blend_mask(5, 5, 1, 1, &[255], Color::rgb(255, 0, 0));
    let pixmap = canvas.into_pixmap();
    let red = pixmap.pixel(0, 0).unwrap();
    assert_eq!((red.red(), red.blue(), red.alpha()), (255, 0, 255));
    let blue = pixmap.pixel(1, 0).unwrap();
    assert_eq!((blue.red(), blue.blue()), (0, 255));
}

#[test]
fn half_alpha_over_white_lightens() {
    let mut canvas = Canvas::new(1, 1).unwrap();
    canvas.fill_rect(0.0, 0.0, 1.0, 1.0, Color::rgb(255, 255, 255));
    canvas.blend_mask(0, 0, 1, 1, &[255], Color::gray(0, 128));
    let px = canvas.into_pixmap().pixel(0, 0).unwrap();
    assert_eq!(px.alpha(), 255);
    assert!((px.red() as i32 - 127).abs() <= 1, "got {}", px.red());
}

#[test]
fn clip_limits_fills_and_glyphs_and_nests() {
    let mut canvas = Canvas::new(4, 1).unwrap();
    canvas.push_clip(1.0, 0.0, 2.0, 1.0, 0.0);
    canvas.fill_rect(0.0, 0.0, 4.0, 1.0, Color::rgb(0, 0, 255));
    canvas.push_clip(2.0, 0.0, 2.0, 1.0, 0.0);
    canvas.blend_mask(0, 0, 4, 1, &[255; 4], Color::rgb(255, 0, 0));
    canvas.pop_clip();
    canvas.pop_clip();
    let pixmap = canvas.into_pixmap();
    let colors: Vec<(u8, u8, u8)> = (0..4)
        .map(|x| {
            let p = pixmap.pixel(x, 0).unwrap();
            (p.red(), p.blue(), p.alpha())
        })
        .collect();
    assert_eq!(
        colors,
        vec![(0, 0, 0), (0, 255, 255), (255, 0, 255), (0, 0, 0)]
    );
}

#[test]
fn sliced_mask_matches_expanded_mask_on_empty_and_filled_canvas() {
    // 3×3 紧凑遮罩，中间列重复 4 次、中间行重复 3 次，展开为 7×6
    let compact: [u8; 9] = [10, 40, 20, 80, 200, 90, 30, 60, 15];
    let mut expanded = Vec::with_capacity(7 * 6);
    for dy in 0..6 {
        let sy = if dy < 1 {
            0
        } else if dy <= 4 {
            1
        } else {
            2
        };
        for dx in 0..7 {
            let sx = if dx < 1 {
                0
            } else if dx <= 5 {
                1
            } else {
                2
            };
            expanded.push(compact[sy * 3 + sx]);
        }
    }
    let color = Color::rgba(30, 80, 120, 180);

    // 空画布快路径与普通路径逐位一致
    let mut a = Canvas::new(9, 8).unwrap();
    a.blend_mask_sliced(1, 1, (3, 3), (1, 4, 1, 3), &compact, color, None);
    let mut b = Canvas::new(9, 8).unwrap();
    b.blend_mask(1, 1, 7, 6, &expanded, color);
    assert_eq!(a.into_pixmap(), b.into_pixmap());

    // 非空画布（含 skip 矩形，随后被不透明矩形盖住）与普通路径逐位一致
    let mut c = Canvas::new(9, 8).unwrap();
    c.fill_rect(0.0, 0.0, 9.0, 8.0, Color::rgb(240, 240, 240));
    c.blend_mask_sliced(
        1,
        1,
        (3, 3),
        (1, 4, 1, 3),
        &compact,
        color,
        Some((2, 2, 7, 6)),
    );
    c.fill_rect(2.0, 2.0, 5.0, 4.0, Color::rgb(255, 255, 255));

    let mut d = Canvas::new(9, 8).unwrap();
    d.fill_rect(0.0, 0.0, 9.0, 8.0, Color::rgb(240, 240, 240));
    d.blend_mask(1, 1, 7, 6, &expanded, color);
    d.fill_rect(2.0, 2.0, 5.0, 4.0, Color::rgb(255, 255, 255));
    assert_eq!(c.into_pixmap(), d.into_pixmap());
}

#[test]
fn dirty_rect_restore_and_copy_helpers_preserve_exact_pixels() {
    let mut base_canvas = Canvas::new(6, 5).unwrap();
    base_canvas.fill_rect(0.0, 0.0, 6.0, 5.0, Color::rgb(10, 20, 30));
    let base = base_canvas.into_pixmap();

    let mut canvas = Canvas::from_pixmap(base.clone());
    let dirty = DirtyRect {
        x: 1,
        y: 2,
        width: 3,
        height: 2,
    };
    canvas.push_dirty_clip(dirty);
    canvas.fill_rect(0.0, 0.0, 6.0, 5.0, Color::rgb(200, 100, 50));
    canvas.pop_clip();

    // 紧凑拷贝只含脏矩形像素
    let mut packed = vec![0u8; dirty.byte_len()];
    assert!(canvas.copy_rect_to(dirty, &mut packed));
    assert!(
        packed
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| *px == [200, 100, 50, 255])
    );
    assert!(!canvas.copy_rect_to(dirty, &mut packed[..4]));

    // 跨步写回（每行多 8 字节对齐填充）只写脏矩形坐标范围
    let stride = 6 * 4 + 8;
    let mut strided = vec![0u8; stride * 5];
    assert!(canvas.copy_rect_to_strided(dirty, &mut strided, stride));
    for y in 0..5usize {
        for x in 0..6usize {
            let off = y * stride + x * 4;
            let expected = if (1..4).contains(&x) && (2..4).contains(&y) {
                [200, 100, 50, 255]
            } else {
                [0, 0, 0, 0]
            };
            assert_eq!(&strided[off..off + 4], &expected, "at ({x}, {y})");
        }
    }

    // 恢复底图后与 base 逐位一致
    canvas.restore_rect(&base, dirty);
    assert_eq!(canvas.as_bytes(), base.data());
    assert_eq!(canvas.pixmap(), &base);
}

#[test]
fn scroll_rect_vertical_shifts_rows_and_returns_exposed_strip() {
    let mut canvas = Canvas::new(4, 6).unwrap();
    for row in 0..6u8 {
        canvas.fill_rect(0.0, row as f32, 4.0, 1.0, Color::rgb(row * 10, 0, 0));
    }
    let region = DirtyRect {
        x: 1,
        y: 1,
        width: 2,
        height: 4,
    };
    let exposed = canvas.scroll_rect_vertical(region, 2);
    assert_eq!(
        exposed,
        DirtyRect {
            x: 1,
            y: 3,
            width: 2,
            height: 2,
        }
    );
    // 区域外第 0 行、第 5 行、第 0 列、第 3 列保持原样
    let px = |c: &Canvas, x: usize, y: usize| c.as_bytes()[(y * 4 + x) * 4];
    assert_eq!(px(&canvas, 1, 0), 0);
    assert_eq!(px(&canvas, 0, 1), 10);
    // 区域内第 1、2 行现在是原来的第 3、4 行
    assert_eq!(px(&canvas, 1, 1), 30);
    assert_eq!(px(&canvas, 2, 2), 40);

    // 向下滚动 1 像素（delta_y = -1）
    let exposed_top = canvas.scroll_rect_vertical(region, -1);
    assert_eq!(
        exposed_top,
        DirtyRect {
            x: 1,
            y: 1,
            width: 2,
            height: 1,
        }
    );
    assert_eq!(px(&canvas, 1, 2), 30);
}

/// 整窗大的叠加会切条并行；与按 100 行一条（不切）逐条叠出来的逐字节相同，含圆角裁剪与半透明。
#[test]
fn banded_composite_matches_strip_by_strip() {
    let (width, height) = (1300_u32, 900_u32);
    let mut layer = Pixmap::new(width - 20, height - 10).unwrap();
    for (index, pixel) in layer.pixels_mut().iter_mut().enumerate() {
        let a = (index * 7 % 256) as u8;
        let c = |k: usize| ((index * k % 256) as u32 * u32::from(a) / 255) as u8;
        *pixel = PremultipliedColorU8::from_rgba(c(3), c(5), c(11), a).unwrap();
    }
    let paint = |canvas: &mut Canvas| {
        canvas.fill_rect(
            0.0,
            0.0,
            width as f32,
            height as f32,
            Color::rgba(30, 60, 90, 200),
        );
        canvas.composite(7, 4, &layer);
    };
    let mut whole = Canvas::new(width, height).unwrap();
    whole.push_clip(0.0, 0.0, width as f32, height as f32, 60.0);
    paint(&mut whole);
    let mut strips = Canvas::new(width, height).unwrap();
    strips.push_clip(0.0, 0.0, width as f32, height as f32, 60.0);
    for top in (0..height).step_by(100) {
        strips.push_clip(0.0, top as f32, width as f32, 100.0, 0.0);
        paint(&mut strips);
        strips.pop_clip();
    }
    assert!(whole.into_pixmap() == strips.into_pixmap());
}

/// 圆角裁剪里画字形这类遮罩：整块在圆角以内的与不裁一样；碰到圆角的照样被裁掉。
#[test]
fn masks_inside_a_rounded_clip_match_unclipped_ones() {
    let data = [200u8; 16];
    let draw = |x: i32, y: i32, clipped: bool| {
        let mut canvas = Canvas::new(40, 40).unwrap();
        if clipped {
            canvas.push_clip(0.0, 0.0, 40.0, 40.0, 10.0);
            canvas.push_clip(4.5, 4.5, 30.0, 30.0, 0.0);
        }
        canvas.blend_mask(x, y, 4, 4, &data, Color::rgb(10, 20, 30));
        if clipped {
            canvas.pop_clip();
            canvas.pop_clip();
        }
        canvas.into_pixmap().data().to_vec()
    };
    assert_eq!(draw(15, 15, true), draw(15, 15, false));
    assert_ne!(draw(3, 15, true), draw(3, 15, false));
    assert_ne!(draw(1, 1, true), draw(1, 1, false));
}
