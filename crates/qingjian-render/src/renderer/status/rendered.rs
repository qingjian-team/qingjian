//! 状态条的渲染结果：位图加各格的点击边界。

use crate::renderer::Rendered;

pub struct RenderedStatus {
    /// 位图与内容区位置。
    pub rendered: Rendered,

    /// 第一格左边界在内容区里的像素 x；左边的装饰（人物等）不接点击。
    pub cell_start: f32,

    /// 各格右边界在内容区里的像素 x，从左到右；点击按 x 落进哪格。
    pub cell_edges: Vec<f32>,
}
