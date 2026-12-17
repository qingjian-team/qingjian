//! 移动端编辑板动作（方向移动、选区开关、全选、复制、剪切、粘贴），供 Android / iOS 宿主壳执行。

mod action;
mod direction;

pub use action::EditAction;
pub use direction::CursorDirection;
