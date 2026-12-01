//! 笔迹 → 模型输入特征。逻辑对齐上游 ochwpro：先按 `demo.py::_simplify_strokes`
//! 把每笔下采样到 8 点，再按 `dataset.py::strokes_to_sequence` 做全字 bbox 归一化
//! （x、y 各自除以自己的跨度，跨度不足 1 按 1），dx/dy 按各自跨度归一，
//! 每笔最后一个点记抬笔；超过 [`MAX_SEQ_LEN`] 个点时截断，截断点记抬笔。

use qingjian_core::Stroke;

/// 模型能吃的序列上限（训练时 `max_seq_len`，位置编码的长度）。
pub(super) const MAX_SEQ_LEN: usize = 512;

/// 每笔最多保留的点数。上游 demo 的 `predict()` 用
/// `_simplify_strokes(max_points_per_stroke=8)` 把触屏密集点降到 CASIA 训练密度
/// （每字 8-24 点）。不下采样时 dx/dy 序列又长又密，模型会把「十」认成符号。
pub(super) const MAX_POINTS_PER_STROKE: usize = 8;

/// 每笔均匀取点、必留首尾（对齐上游 `_simplify_strokes`）。
fn simplify_strokes(strokes: &[Stroke]) -> Vec<Stroke> {
    strokes
        .iter()
        .map(|stroke| {
            let n = stroke.points.len();
            if n <= MAX_POINTS_PER_STROKE {
                return stroke.clone();
            }
            let step = (n - 1) as f32 / (MAX_POINTS_PER_STROKE - 1) as f32;
            let points = (0..MAX_POINTS_PER_STROKE)
                .map(|i| {
                    let index = ((i as f32 * step).round() as usize).min(n - 1);
                    stroke.points[index]
                })
                .collect();
            Stroke { points }
        })
        .collect()
}

/// 一行 5 维：`[x_norm, y_norm, dx_norm, dy_norm, pen_down]`。
pub(super) fn strokes_to_features(strokes: &[Stroke]) -> Vec<[f32; 5]> {
    let strokes = simplify_strokes(strokes);
    let mut points: Vec<(f32, f32)> = Vec::new();
    let mut pen_down: Vec<f32> = Vec::new();
    for stroke in &strokes {
        for &(x, y) in &stroke.points {
            points.push((x, y));
            pen_down.push(1.0);
        }
        // 每笔最后一个点记抬笔
        if let Some(last) = pen_down.last_mut() {
            *last = 0.0;
        }
    }
    if points.is_empty() {
        return Vec::new();
    }

    let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
    let (mut min_y, mut max_y) = (f32::MAX, f32::MIN);
    for &(x, y) in &points {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let range_x = (max_x - min_x).max(1.0);
    let range_y = (max_y - min_y).max(1.0);

    let mut previous = points[0];
    let mut sequence = Vec::with_capacity(points.len().min(MAX_SEQ_LEN));
    for (index, &(x, y)) in points.iter().enumerate() {
        let (dx, dy) = if index == 0 {
            (0.0, 0.0)
        } else {
            (x - previous.0, y - previous.1)
        };
        previous = (x, y);
        sequence.push([
            (x - min_x) / range_x,
            (y - min_y) / range_y,
            dx / range_x,
            dy / range_y,
            pen_down[index],
        ]);
    }
    if sequence.len() > MAX_SEQ_LEN {
        sequence.truncate(MAX_SEQ_LEN);
        if let Some(last) = sequence.last_mut() {
            last[4] = 0.0;
        }
    }
    sequence
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(points: &[(f32, f32)]) -> Stroke {
        Stroke {
            points: points.to_vec(),
        }
    }

    #[test]
    fn 两笔的横竖特征() {
        // 「十」：横 (10,50)→(90,50)、竖 (50,10)→(50,90)
        let features = strokes_to_features(&[
            stroke(&[(10.0, 50.0), (90.0, 50.0)]),
            stroke(&[(50.0, 10.0), (50.0, 90.0)]),
        ]);
        assert_eq!(features.len(), 4);
        // 每笔最后一个点抬笔
        assert_eq!(features[1][4], 0.0);
        assert_eq!(features[3][4], 0.0);
        // 起点归一化：全字 bbox 是 (10..90, 10..90)，横的起点 (10,50) → (0, 0.5)
        assert_eq!(features[0][0], 0.0);
        assert!((features[0][1] - 0.5).abs() < 1e-6);
        // 第一点的 dx、dy 是 0
        assert_eq!(features[0][2], 0.0);
        assert_eq!(features[0][3], 0.0);
        // 横的第二点：x 到头（1.0），dy 是 0
        assert!((features[1][0] - 1.0).abs() < 1e-6);
        assert_eq!(features[1][3], 0.0);
    }

    #[test]
    fn 单点与空笔迹() {
        // 只有一个点：跨度不足按 1 归一，全 0
        let features = strokes_to_features(&[stroke(&[(5.0, 5.0)])]);
        assert_eq!(features.len(), 1);
        assert_eq!(features[0][0], 0.0);
        assert_eq!(features[0][4], 0.0);
        // 空笔迹不出特征
        assert!(strokes_to_features(&[]).is_empty());
    }

    #[test]
    fn 密集笔迹下采样到八点() {
        // 真机一笔几百点：均匀取 8 点、首尾保留，抬笔落在最后一点
        let dense: Vec<(f32, f32)> = (0..200).map(|i| (i as f32, i as f32 * 0.5)).collect();
        let features = strokes_to_features(&[stroke(&dense)]);
        assert_eq!(features.len(), MAX_POINTS_PER_STROKE);
        assert_eq!(features[0][0], 0.0);
        assert_eq!(features[0][1], 0.0);
        assert_eq!(features[MAX_POINTS_PER_STROKE - 1][0], 1.0);
        assert_eq!(features[MAX_POINTS_PER_STROKE - 1][1], 1.0);
        assert_eq!(features[MAX_POINTS_PER_STROKE - 1][4], 0.0);
        // 不足 8 点的笔原样保留（两笔「十」各 2 点 → 4 点）
        let few = strokes_to_features(&[
            stroke(&[(10.0, 50.0), (90.0, 50.0)]),
            stroke(&[(50.0, 10.0), (50.0, 90.0)]),
        ]);
        assert_eq!(few.len(), 4);
    }

    #[test]
    fn 多笔累计超上限时截断() {
        // 64 笔 × 8 点 = 512，再加一笔就越界；截断点记抬笔
        let mut strokes: Vec<Stroke> = (0..65)
            .map(|_| stroke(&[(0.0, 0.0), (10.0, 0.0), (20.0, 0.0), (30.0, 0.0),
                              (40.0, 0.0), (50.0, 0.0), (60.0, 0.0), (70.0, 0.0)]))
            .collect();
        let features = strokes_to_features(&strokes);
        assert_eq!(features.len(), MAX_SEQ_LEN);
        assert_eq!(features[MAX_SEQ_LEN - 1][4], 0.0);
        strokes.clear();
    }
}
