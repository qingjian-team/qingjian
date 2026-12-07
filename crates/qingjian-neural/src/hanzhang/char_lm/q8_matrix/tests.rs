//! Q8 矩阵乘的测试：各内核与标量路径、f32 乘积对拍。

use super::{Q8Matrix, quantize_rows_into, scalar_dequantize, scalar_dot_q8};

/// 量化后的乘积与 f32 相差在量化误差内；4×4 / 4×1 / 1×4 / 1×1 与偏置融合均与标量路径一致。
#[test]
fn matmul_tracks_the_float_product() {
    let (rows, cols, m) = (70, 96, 5);
    let weight: Vec<f32> = (0..rows * cols)
        .map(|i| ((i * 37 % 101) as f32 - 50.0) / 40.0)
        .collect();
    let x: Vec<f32> = (0..m * cols)
        .map(|i| ((i * 13 % 29) as f32 - 14.0) / 10.0)
        .collect();
    let bias: Vec<f32> = (0..rows).map(|i| (i as f32 - 35.0) * 0.01).collect();
    let q = Q8Matrix::quantize(&weight, rows, cols).unwrap();
    let got = q.matmul(&x, m);
    let got_biased = q.matmul_with_bias(&x, m, Some(&bias));
    let got_single = q.matmul_with_bias(&x[..cols], 1, Some(&bias));
    let mut xq = Vec::new();
    let mut xs = Vec::new();
    quantize_rows_into(&x, &mut xq, &mut xs);
    let blocks = cols / 32;
    for i in 0..m {
        for j in 0..rows {
            let xi = &x[i * cols..(i + 1) * cols];
            let exact: f32 = xi
                .iter()
                .zip(&weight[j * cols..(j + 1) * cols])
                .map(|(a, b)| a * b)
                .sum();
            let scalar = scalar_dot_q8(
                &q.weights[j * cols..(j + 1) * cols],
                &q.scales[j * blocks..(j + 1) * blocks],
                &xq[i * cols..(i + 1) * cols],
                &xs[i * blocks..(i + 1) * blocks],
            );
            let fast = got[i * rows + j];
            let bound: f32 = xi.iter().map(|a| a.abs() * 3.0 / 254.0).sum::<f32>() + 0.05;
            assert!((fast - exact).abs() <= bound, "{i},{j}: {fast} vs {exact}");
            assert!((fast - scalar).abs() < 1e-3, "{i},{j}: {fast} vs {scalar}");
            assert!(
                (got_biased[i * rows + j] - (fast + bias[j])).abs() < 1e-4,
                "bias mismatch at {i},{j}"
            );
            if i == 0 {
                assert!(
                    (got_single[j] - got_biased[j]).abs() < 1e-4,
                    "m=1 path mismatch at {j}"
                );
            }
        }
    }
    let mut deq_fast = vec![0f32; cols];
    let mut deq_scalar = vec![0f32; cols];
    q.row_into(3, &mut deq_fast);
    scalar_dequantize(
        &q.weights[3 * cols..4 * cols],
        &q.scales[3 * blocks..4 * blocks],
        &mut deq_scalar,
    );
    for (a, b) in deq_fast.iter().zip(&deq_scalar) {
        assert!((a - b).abs() < 1e-5, "dequantize mismatch: {a} vs {b}");
    }
    assert!(Q8Matrix::quantize(&weight, rows * 2, cols / 2).is_none());

    // 覆盖偶数块（128 = 4 块，主路径 512-bit 2 块一步）与严格 [-127, 127] 范围
    let (rows2, cols2, m2) = (68, 128, 9);
    let w2: Vec<f32> = (0..rows2 * cols2)
        .map(|i| ((i * 23 % 97) as f32 - 48.0) / 30.0)
        .collect();
    let x2: Vec<f32> = (0..m2 * cols2)
        .map(|i| ((i * 19 % 41) as f32 - 20.0) / 12.0)
        .collect();
    let q2 = Q8Matrix::quantize(&w2, rows2, cols2).unwrap();
    assert!(q2.weights.iter().all(|&v| (-127..=127).contains(&v)));
    let got2 = q2.matmul(&x2, m2);
    let mut xq2 = Vec::new();
    let mut xs2 = Vec::new();
    quantize_rows_into(&x2, &mut xq2, &mut xs2);
    assert!(xq2.iter().all(|&v| (-127..=127).contains(&v)));
    let b2 = cols2 / 32;
    for i in 0..m2 {
        for j in 0..rows2 {
            let scalar = scalar_dot_q8(
                &q2.weights[j * cols2..(j + 1) * cols2],
                &q2.scales[j * b2..(j + 1) * b2],
                &xq2[i * cols2..(i + 1) * cols2],
                &xs2[i * b2..(i + 1) * b2],
            );
            let fast = got2[i * rows2 + j];
            assert!(
                (fast - scalar).abs() < 1e-3,
                "even-block mismatch {i},{j}: {fast} vs {scalar}"
            );
        }
    }

    // 验证 matmul_rows_into 行剪枝路径与全量 matmul 严格一致
    let subset: Vec<u32> = vec![0, 3, 7, 11, 15, 29, 44, 61, 67];
    let mut sub_out = vec![0.0f32; m2 * subset.len()];
    q2.matmul_rows_into(&x2, m2, &subset, &mut xq2, &mut xs2, &mut sub_out);
    for i in 0..m2 {
        for (k, &row) in subset.iter().enumerate() {
            let got_sub = sub_out[i * subset.len() + k];
            let got_full = got2[i * rows2 + row as usize];
            assert!(
                (got_sub - got_full).abs() < 1e-4,
                "subset mismatch {i},{row}: {got_sub} vs {got_full}"
            );
        }
    }
}
