//! 手写识别方。
//!
//! 与 [`crate::voice`] 的 [`Transcriber`](crate::Transcriber) 并列：接口在 Core、实现可以跑本地模型或调云端，
//! 但 Core 不读文件、不跑模型——实现由平台壳装配后交给 [`crate::Engine`] 的使用者（壳的 Session）。
//! 壳把书写区的笔迹按原样交进来（像素坐标，不做归一化），实现自己归一化。

/// 一笔：一次落笔到抬笔之间的点序（书写区像素坐标）。
#[derive(Debug, Clone, Default)]
pub struct Stroke {
    pub points: Vec<(f32, f32)>,
}

/// 识别出的一个候选字。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokeCandidate {
    pub ch: char,
    pub confidence: f32,
}

/// 把一串笔迹识别成候选字。实现按置信度从高到低返回，最多给 [`crate::handwriting::HANDWRITE_CANDIDATES_MAX`] 条。
pub trait HandwritingRecognizer: Send {
    /// 模型装好了没有；`false` 时壳提示「模型未就绪」，书写区还能画但不能识别。
    fn available(&self) -> bool;

    /// 识别累计笔迹（一次落笔到抬笔是一笔）。整字单字识别，叠写是后续的事。
    fn recognize(&mut self, strokes: &[Stroke]) -> Vec<StrokeCandidate>;
}

/// 手写候选最多几条：候选条一屏放得下，再多没意义。
pub const HANDWRITE_CANDIDATES_MAX: usize = 8;

/// 不识别：还没接模型（或模型没装好）时用，[`HandwritingRecognizer::available`] 为 `false`。
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHandwriting;

impl HandwritingRecognizer for NoHandwriting {
    fn available(&self) -> bool {
        false
    }

    fn recognize(&mut self, _strokes: &[Stroke]) -> Vec<StrokeCandidate> {
        Vec::new()
    }
}
