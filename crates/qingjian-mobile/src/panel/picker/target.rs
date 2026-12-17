//! 键盘选择面板里一格切到哪里。

use crate::layout::KeyboardMode;

/// 键盘选择面板项定义。
#[derive(Clone, Copy)]
pub(in crate::panel) enum PickerTarget {
    Chinese(KeyboardMode),
    English,
    Japanese,
}
