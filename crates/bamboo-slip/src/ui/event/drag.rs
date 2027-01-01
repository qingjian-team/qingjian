//! 拖动回调里的指针位置与阶段。

/// 一次拖动回调：捕获元素内的横向比例、根坐标像素位置、是否刚按下。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    /// 指针在捕获元素里的横向位置：0 左，1 右，元素外夹到两端。
    pub fraction: f32,

    /// 指针在根坐标里的位置（像素）。
    pub x: f32,
    pub y: f32,

    /// 这是按下那一下（第一次回调）；之后按住移动的都是 `false`。
    pub started: bool,
}
