//! 按行 int8 矩阵乘的测试：各形状下与 f32 乘积对拍。

use super::*;

fn lcg(state: &mut u64) -> f32 {
    *state = state
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    ((*state >> 33) as u32) as f32 / (u32::MAX as f32 / 2.0) - 1.0
}

#[test]
fn matmul_tracks_float_product_across_shapes() {
    let mut seed = 0x51a7_9c3d_1234_5678u64;
    // 覆盖 8×8 / 8×4 / 8×2 / 2×2 各类奇偶尾块以及并行切分路径
    let shapes = [
        (1, 32, 1),
        (7, 32, 3),
        (15, 64, 5),
        (17, 64, 9),
        (64, 128, 13),
        (130, 128, 37),
        (256, 256, 32),
    ];
    for (rows, cols, m) in shapes {
        let mut w = vec![0.0f32; rows * cols];
        for v in &mut w {
            *v = lcg(&mut seed);
        }
        let mut x = vec![0.0f32; m * cols];
        for v in &mut x {
            *v = lcg(&mut seed);
        }
        let mut bias = vec![0.0f32; rows];
        for v in &mut bias {
            *v = lcg(&mut seed) * 0.5;
        }

        let mat = Q8RowMatrix::quantize_from_rows(rows, cols, |r, dst| {
            dst.copy_from_slice(&w[r * cols..(r + 1) * cols]);
        })
        .expect("cols is multiple of 32");

        let mut scratch = QuantScratch::default();
        let mut out = vec![0.0f32; m * rows];
        mat.matmul_into(&x, m, Some(&bias), &mut scratch, &mut out);

        let mut max_err = 0.0f32;
        let mut ref_rms = 0.0f64;
        let mut err_rms = 0.0f64;
        for i in 0..m {
            for r in 0..rows {
                let mut acc = bias[r] as f64;
                for k in 0..cols {
                    acc += w[r * cols + k] as f64 * x[i * cols + k] as f64;
                }
                let diff = (out[i * rows + r] as f64 - acc).abs();
                max_err = max_err.max(diff as f32);
                ref_rms += acc * acc;
                err_rms += diff * diff;
            }
        }
        let rel = (err_rms / ref_rms.max(1e-12)).sqrt();
        assert!(
            rel < 0.025,
            "shape=({rows},{cols},{m}) rel={rel:.4} max_err={max_err:.4}"
        );

        // 验证无 bias 分支
        mat.matmul_into(&x, m, None, &mut scratch, &mut out);
        let mut err_nobias = 0.0f64;
        let mut ref_nobias = 0.0f64;
        for i in 0..m {
            for r in 0..rows {
                let mut acc = 0.0f64;
                for k in 0..cols {
                    acc += w[r * cols + k] as f64 * x[i * cols + k] as f64;
                }
                let diff = (out[i * rows + r] as f64 - acc).abs();
                ref_nobias += acc * acc;
                err_nobias += diff * diff;
            }
        }
        let rel_nb = (err_nobias / ref_nobias.max(1e-12)).sqrt();
        assert!(
            rel_nb < 0.025,
            "nobias shape=({rows},{cols},{m}) rel={rel_nb:.4}"
        );
    }
}
