//! 快路径向量算子与标量参考实现对拍。

use super::ops::{add_inplace, axpy_f32, dot_f32, gelu_erf_chunk, layer_norm_rows};

#[test]
fn simd_kernels_match_scalar_reference() {
    let mut vals: Vec<f32> = (-200..=200).map(|i| i as f32 * 0.05).collect();
    let expected_gelu: Vec<f32> = vals
        .iter()
        .map(|&x| {
            let z = (x * std::f32::consts::FRAC_1_SQRT_2).abs();
            let t = 1.0 / (1.0 + 0.327_591_1 * z);
            let poly = t
                * (0.254_829_6
                    + t * (-0.284_496_72
                        + t * (1.421_413_8 + t * (-1.453_152_1 + t * 1.061_405_4))));
            let erf_abs = 1.0 - poly * (-z * z).exp();
            let erf = if x < 0.0 { -erf_abs } else { erf_abs };
            0.5 * x * (1.0 + erf)
        })
        .collect();
    gelu_erf_chunk(&mut vals);
    for (i, (&got, &exp)) in vals.iter().zip(&expected_gelu).enumerate() {
        assert!(
            (got - exp).abs() < 1e-5,
            "gelu mismatch at {i}: got {got} vs exp {exp}"
        );
    }

    let a: Vec<f32> = (0..71).map(|i| (i as f32 - 35.0) * 0.13).collect();
    let b: Vec<f32> = (0..71).map(|i| (i as f32 - 20.0) * 0.07).collect();
    let ref_dot: f32 = a.iter().zip(&b).map(|(x, y)| x * y).sum();
    assert!((dot_f32(&a, &b) - ref_dot).abs() < 1e-4);

    let mut dst = a.clone();
    axpy_f32(&mut dst, &b, 0.35);
    for (i, ((&d, &oa), &ob)) in dst.iter().zip(&a).zip(&b).enumerate() {
        assert!((d - (oa + 0.35 * ob)).abs() < 1e-5, "axpy mismatch at {i}");
    }

    let mut sum_dst = a.clone();
    add_inplace(&mut sum_dst, &b);
    for (i, ((&d, &oa), &ob)) in sum_dst.iter().zip(&a).zip(&b).enumerate() {
        assert!((d - (oa + ob)).abs() < 1e-5, "add mismatch at {i}");
    }

    let c = 67;
    let x: Vec<f32> = (0..2 * c)
        .map(|i| ((i * 17 % 53) as f32 - 26.0) * 0.2)
        .collect();
    let gamma: Vec<f32> = (0..c).map(|i| 0.8 + i as f32 * 0.01).collect();
    let beta: Vec<f32> = (0..c).map(|i| -0.1 + i as f32 * 0.005).collect();
    let mut out = vec![0.0f32; 2 * c];
    layer_norm_rows(&x, 2, c, &gamma, &beta, &mut out);
    for row in 0..2 {
        let src = &x[row * c..(row + 1) * c];
        let mean: f32 = src.iter().sum::<f32>() / c as f32;
        let var: f32 = src.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / c as f32;
        let inv_std = 1.0 / (var + 1e-5).sqrt();
        for i in 0..c {
            let want = (src[i] - mean) * inv_std * gamma[i] + beta[i];
            assert!(
                (out[row * c + i] - want).abs() < 1e-5,
                "ln mismatch at {row},{i}"
            );
        }
    }
}
