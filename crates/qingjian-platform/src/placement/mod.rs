//! 浮窗摆在屏幕哪里：候选窗贴着光标行、键位提示贴着候选窗、右键菜单贴着鼠标。
//! 坐标一律 y 向下；左下为原点的平台把 y 取负再传。单位由壳定（macOS 是点，Windows 是物理像素），同一次调用里一致即可。

mod caret;
mod key_hint;
mod pointer;
mod rect;

pub use caret::{CaretGaps, CaretPlacement, beside_caret, beside_caret_with_preference};
pub use key_hint::{KEY_HINT_GAP, KeyHintSide, beside_candidates};
pub use pointer::at_pointer;
pub use rect::Rect;
