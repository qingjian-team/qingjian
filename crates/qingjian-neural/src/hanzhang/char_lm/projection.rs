//! 线性层 `x · wᵀ (+ b)`：权重 f32（或 Metal 上 f16）原样乘，或量化成 [`Q8Matrix`]。

use std::sync::Arc;

use candle_core::{DType, Module, Result, Tensor};
use candle_nn::{Linear, VarBuilder};

use super::q8_matrix::Q8Matrix;

pub(super) enum Projection {
    Dense(Linear),

    Quantized {
        matrix: Arc<Q8Matrix>,

        bias: Option<Vec<f32>>,
    },
}

impl Projection {
    /// 带偏置的线性层，权重名 `weight`、偏置名 `bias`（与 `candle_nn::linear` 一致）。
    pub fn load(vb: VarBuilder, input: usize, output: usize, quantize: bool) -> Result<Self> {
        let weight = vb.get((output, input), "weight")?;
        let bias = vb.get(output, "bias")?;
        Self::new(weight, Some(bias), quantize)
    }

    /// 不带偏置、直接给权重（输出层复用词嵌入）。
    pub fn tied(weight: Tensor, quantize: bool) -> Result<Self> {
        Self::new(weight, None, quantize)
    }

    /// 已经量好的矩阵直接当线性层用（与词嵌入表共享同一份权重）。
    pub fn from_matrix(matrix: Arc<Q8Matrix>) -> Self {
        Self::Quantized { matrix, bias: None }
    }

    /// 供 CPU 零分配快路径共享 Q8 矩阵与偏置（零权重拷贝）。
    pub(super) fn to_cpu_linear(&self) -> Option<super::cpu_fast::CpuLinear> {
        match self {
            Self::Quantized { matrix, bias } => Some(super::cpu_fast::CpuLinear {
                matrix: matrix.clone(),
                bias: bias.clone(),
            }),
            Self::Dense(_) => None,
        }
    }

    fn new(weight: Tensor, bias: Option<Tensor>, quantize: bool) -> Result<Self> {
        if quantize {
            let (rows, cols) = weight.dims2()?;
            let values = weight
                .to_dtype(DType::F32)?
                .flatten_all()?
                .to_vec1::<f32>()?;
            if let Some(matrix) = Q8Matrix::quantize(&values, rows, cols) {
                let bias_vec = match bias {
                    Some(b) => Some(b.to_dtype(DType::F32)?.to_vec1::<f32>()?),
                    None => None,
                };
                return Ok(Self::Quantized {
                    matrix: Arc::new(matrix),
                    bias: bias_vec,
                });
            }
        }
        Ok(Self::Dense(Linear::new(weight, bias)))
    }

    pub fn forward(&self, x: &Tensor) -> Result<Tensor> {
        let (matrix, bias) = match self {
            Self::Dense(linear) => return linear.forward(x),
            Self::Quantized { matrix, bias } => (matrix, bias),
        };
        let mut dims = x.dims().to_vec();
        let m = x.elem_count() / matrix.cols();
        let values = x.flatten_all()?.to_vec1::<f32>()?;
        if let Some(last) = dims.last_mut() {
            *last = matrix.rows();
        }
        Tensor::from_vec(
            matrix.matmul_with_bias(&values, m, bias.as_deref()),
            dims,
            x.device(),
        )
    }
}
