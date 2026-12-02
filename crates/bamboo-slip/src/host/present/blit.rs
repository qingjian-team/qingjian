//! 把画好的位图拷进窗口的缓冲（每像素预乘的 `0xAARRGGBB`；透明窗口靠 alpha，普通窗口系统不看它）。

use tiny_skia::Pixmap;

/// 位图里内容区左上角 `(left, top)` 对齐窗口左上角；窗口比位图大的部分填黑。
pub(super) fn blit(
    pixmap: &Pixmap,
    (left, top): (u32, u32),
    buffer: &mut [u32],
    width: u32,
    height: u32,
) {
    let pixels = pixmap.pixels();
    let stride = pixmap.width();
    let left_usize = left as usize;
    let copy_len = (width as usize).min(stride.saturating_sub(left) as usize);
    for y in 0..height {
        let row = &mut buffer[(y * width) as usize..((y + 1) * width) as usize];
        let source_y = y + top;
        if source_y >= pixmap.height() || copy_len == 0 {
            row.fill(0);
            continue;
        }
        let start = (source_y * stride) as usize + left_usize;
        let src = &pixels[start..start + copy_len];
        for (out, pixel) in row[..copy_len].iter_mut().zip(src) {
            *out = (u32::from(pixel.alpha()) << 24)
                | (u32::from(pixel.red()) << 16)
                | (u32::from(pixel.green()) << 8)
                | u32::from(pixel.blue());
        }
        if copy_len < row.len() {
            row[copy_len..].fill(0);
        }
    }
}
