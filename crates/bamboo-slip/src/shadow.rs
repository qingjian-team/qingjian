//! 阴影用的模糊：三遍盒式模糊近似高斯，作用在一张 alpha 遮罩上。

/// 模糊半径（像素）：三遍盒式模糊每遍的半窗宽。
pub fn radius(blur: f32) -> usize {
    (blur / 2.0).round().max(1.0) as usize
}

/// 模糊 `mask`（`width × height` 的 alpha），`blur` 是像素，与 CSS 的模糊半径大致相当；边界外当 0。
pub fn blur(mask: &mut [u8], width: usize, height: usize, blur: f32) {
    if width == 0 || height == 0 {
        return;
    }
    let radius = radius(blur);
    let window = (2 * radius + 1) as u32;
    let divider = Divider::new(window);
    let mut scratch = vec![0u8; width * height];
    let mut sums = vec![0u32; width];
    for _ in 0..3 {
        box_blur_horizontal(mask, &mut scratch, width, height, radius, divider);
        box_blur_vertical(&scratch, mask, &mut sums, width, height, radius, divider);
    }
}

/// 模糊在形状四周能铺开多远（像素）。
pub fn reach(blur: f32) -> f32 {
    blur * 2.0
}

/// 盒式模糊的定点除法：把每像素的整数除法换成乘以倒数右移，在 `window <= 65535` 且
/// `sum <= 255 * window` 时与 `(sum + window / 2) / window` 逐位一致。
#[derive(Clone, Copy)]
struct Divider {
    window: u32,

    half: u32,

    /// `ceil(2^40 / window)`；`window > 65535` 时为 0，退回普通除法。
    recip: u64,
}

impl Divider {
    const SHIFT: u32 = 40;

    fn new(window: u32) -> Self {
        let recip = if window <= 65535 {
            (1u64 << Self::SHIFT).div_ceil(u64::from(window))
        } else {
            0
        };
        Self {
            window,
            half: window / 2,
            recip,
        }
    }

    #[inline(always)]
    fn divide(self, sum: u32) -> u8 {
        if self.recip != 0 {
            ((u64::from(sum + self.half) * self.recip) >> Self::SHIFT) as u8
        } else {
            ((sum + self.half) / self.window) as u8
        }
    }
}

fn box_blur_horizontal(
    src: &[u8],
    dst: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    divider: Divider,
) {
    for row in 0..height {
        let start = row * width;
        let end = start + width;
        box_blur_line(&src[start..end], &mut dst[start..end], radius, divider);
    }
}

/// 纵向盒式模糊：按行扫、维护一整行的列和，避免按列跨步读写的缓存失效。
fn box_blur_vertical(
    src: &[u8],
    dst: &mut [u8],
    sums: &mut [u32],
    width: usize,
    height: usize,
    radius: usize,
    divider: Divider,
) {
    sums.fill(0);
    let init_rows = (radius + 1).min(height);
    for row in 0..init_rows {
        let line = &src[row * width..(row + 1) * width];
        for (sum, &value) in sums.iter_mut().zip(line) {
            *sum += u32::from(value);
        }
    }
    for row in 0..height {
        let out = &mut dst[row * width..(row + 1) * width];
        let add = (row + radius + 1 < height)
            .then(|| &src[(row + radius + 1) * width..(row + radius + 2) * width]);
        let sub = (row >= radius).then(|| &src[(row - radius) * width..(row - radius + 1) * width]);
        match (add, sub) {
            (Some(add), Some(sub)) => {
                for i in 0..width {
                    let s = sums[i];
                    out[i] = divider.divide(s);
                    sums[i] = s + u32::from(add[i]) - u32::from(sub[i]);
                }
            }
            (Some(add), None) => {
                for i in 0..width {
                    let s = sums[i];
                    out[i] = divider.divide(s);
                    sums[i] = s + u32::from(add[i]);
                }
            }
            (None, Some(sub)) => {
                for i in 0..width {
                    let s = sums[i];
                    out[i] = divider.divide(s);
                    sums[i] = s - u32::from(sub[i]);
                }
            }
            (None, None) => {
                for i in 0..width {
                    out[i] = divider.divide(sums[i]);
                }
            }
        }
    }
}

/// 一维盒式模糊，窗口 `2r + 1`，边界外当 0；滑动窗口 O(n)。
fn box_blur_line(src: &[u8], dst: &mut [u8], radius: usize, divider: Divider) {
    let n = src.len();
    let mut sum: u32 = src.iter().take(radius + 1).map(|&v| u32::from(v)).sum();
    // 窗口比整行窄时拆成左斜坡、中间稳态（无分支）、右斜坡三段
    if 2 * radius + 1 < n {
        let mid_end = n - radius - 1;
        for i in 0..radius {
            dst[i] = divider.divide(sum);
            sum += u32::from(src[i + radius + 1]);
        }
        for i in radius..mid_end {
            dst[i] = divider.divide(sum);
            sum = sum + u32::from(src[i + radius + 1]) - u32::from(src[i - radius]);
        }
        for i in mid_end..n {
            dst[i] = divider.divide(sum);
            sum -= u32::from(src[i - radius]);
        }
    } else {
        for i in 0..n {
            dst[i] = divider.divide(sum);
            if i + radius + 1 < n {
                sum += u32::from(src[i + radius + 1]);
            }
            if i >= radius {
                sum -= u32::from(src[i - radius]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reference_line(src: &[u8], dst: &mut [u8], radius: usize) {
        let n = src.len();
        let window = (2 * radius + 1) as u32;
        let mut sum: u32 = src.iter().take(radius + 1).map(|&v| u32::from(v)).sum();
        for i in 0..n {
            dst[i] = ((sum + window / 2) / window) as u8;
            if i + radius + 1 < n {
                sum += u32::from(src[i + radius + 1]);
            }
            if i >= radius {
                sum -= u32::from(src[i - radius]);
            }
        }
    }

    fn reference_blur(mask: &mut [u8], width: usize, height: usize, blur: f32) {
        let radius = radius(blur);
        for _ in 0..3 {
            let mut row_buf = vec![0u8; width];
            for row in 0..height {
                reference_line(&mask[row * width..(row + 1) * width], &mut row_buf, radius);
                mask[row * width..(row + 1) * width].copy_from_slice(&row_buf);
            }
            let mut col_in = vec![0u8; height];
            let mut col_out = vec![0u8; height];
            for col in 0..width {
                for row in 0..height {
                    col_in[row] = mask[row * width + col];
                }
                reference_line(&col_in, &mut col_out, radius);
                for row in 0..height {
                    mask[row * width + col] = col_out[row];
                }
            }
        }
    }

    #[test]
    fn blur_spreads_and_preserves_mass() {
        let src = [0, 0, 255, 0, 0];
        let mut dst = [0u8; 5];
        box_blur_line(&src, &mut dst, 1, Divider::new(3));
        assert_eq!(dst, [0, 85, 85, 85, 0]);
    }

    #[test]
    fn divider_matches_integer_division_exactly() {
        for r in 1..=200usize {
            let window = (2 * r + 1) as u32;
            let divider = Divider::new(window);
            for sum in 0..=255 * window {
                assert_eq!(
                    divider.divide(sum),
                    ((sum + window / 2) / window) as u8,
                    "window={window} sum={sum}"
                );
            }
        }
    }

    #[test]
    fn optimized_blur_is_bit_exact_with_reference() {
        for &(w, h, b) in &[
            (1, 1, 2.0),
            (5, 3, 12.0),
            (17, 23, 6.0),
            (64, 48, 24.0),
            (120, 90, 42.0),
        ] {
            let mut fast: Vec<u8> = (0..w * h).map(|i| ((i * 37 + 13) % 256) as u8).collect();
            let mut slow = fast.clone();
            blur(&mut fast, w, h, b);
            reference_blur(&mut slow, w, h, b);
            assert_eq!(fast, slow, "mismatch at {w}x{h} blur={b}");
        }
    }
}
