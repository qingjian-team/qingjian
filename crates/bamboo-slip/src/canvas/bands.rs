//! 大面积的逐像素操作按行切成几条，分给几个线程同时画：各行之间互不相干，结果与一个线程画完全一样。
//!
//! 用自己的小线程池，不占 rayon 的全局线程池（使用方可能拿它跑模型推理，混在一起会互相排队）；
//! 调用方自己也领一条，所以最多 [`THREADS`] 个线程同时画。

use std::ops::Range;
use std::sync::OnceLock;

use rayon::{ThreadPool, ThreadPoolBuilder};

/// 最多几个线程同时画（含调用方）：整窗约一两百万像素，按 [`MIN_BAND_PIXELS`] 切也就四五条，再多线程用不上。
const THREADS: usize = 4;

/// 一条至少多少像素：再小的话线程交接的开销比省下的还多。
const MIN_BAND_PIXELS: usize = 1 << 18;

/// 画布的线程池，第一次切条时建；建不起来（或只有一个核）时一律在调用方画。
fn pool() -> Option<&'static ThreadPool> {
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let helpers = THREADS.min(cores).saturating_sub(1);
        if helpers == 0 {
            return None;
        }
        ThreadPoolBuilder::new()
            .num_threads(helpers)
            .thread_name(|index| format!("canvas-{index}"))
            .build()
            .ok()
    })
    .as_ref()
}

/// 对 `rows` 这些行调 `paint(行号范围, 这些行的像素)`：`pixels` 是整张画布，一行 `stride` 个元素，
/// `width` 是每行实际要画的像素数（只用来估算工作量）。够大时切成几条并行，否则整段交给调用方。
pub(super) fn split_rows<T: Send>(
    pixels: &mut [T],
    stride: usize,
    rows: Range<usize>,
    width: usize,
    paint: impl Fn(Range<usize>, &mut [T]) + Sync,
) {
    let count = rows.len();
    let bands = (count * width / MIN_BAND_PIXELS)
        .clamp(1, THREADS)
        .min(count.max(1));
    let pool = pool().filter(|_| bands > 1);
    let area = &mut pixels[rows.start * stride..rows.end * stride];
    let Some(pool) = pool else {
        paint(rows, area);
        return;
    };
    let per_band = count.div_ceil(bands);
    let mut slices = Vec::with_capacity(bands);
    let mut rest = area;
    let mut start = rows.start;
    while start < rows.end {
        let end = (start + per_band).min(rows.end);
        let (band, tail) = rest.split_at_mut((end - start) * stride);
        slices.push((start..end, band));
        rest = tail;
        start = end;
    }
    let paint = &paint;
    let mut slices = slices.into_iter();
    let first = slices.next();
    pool.in_place_scope(|scope| {
        for (range, band) in slices {
            scope.spawn(move |_| paint(range, band));
        }
        if let Some((range, band)) = first {
            paint(range, band);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::split_rows;

    #[test]
    fn every_row_is_painted_once_with_its_own_index() {
        let (stride, rows) = (700, 1500);
        let mut pixels = vec![0_u32; stride * rows];
        split_rows(&mut pixels, stride, 3..1497, stride, |range, band| {
            for (offset, row) in band.chunks_mut(stride).enumerate() {
                for pixel in row {
                    *pixel += (range.start + offset) as u32 + 1;
                }
            }
        });
        for (index, row) in pixels.chunks(stride).enumerate() {
            let expected = if (3..1497).contains(&index) {
                index as u32 + 1
            } else {
                0
            };
            assert!(row.iter().all(|&pixel| pixel == expected), "row {index}");
        }
    }
}
