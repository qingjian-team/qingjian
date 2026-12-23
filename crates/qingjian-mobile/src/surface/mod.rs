//! 移动端键盘画面渲染器：静态底图缓存 + 零克隆脏矩形局部重画，画在 `bamboo-slip` 之上。

mod copy;
mod frame;
pub(crate) mod icons;
mod key;
mod popup;
mod renderer;
mod side;
mod snapshot;
mod strip;
mod trail;

pub use frame::SurfaceFrame;
pub(crate) use popup::measure_choice_widths;
pub use renderer::KeyboardSurface;
