//! 分体键盘单行键位描述。

use super::HalfAlign;
use crate::layout::build::key_spec::KeySpec;

/// 分体键盘的一行键位描述。
pub(in crate::layout) enum SplitRow {
    /// 左右独立半区（中间留出分体中缝）。
    Halves {
        /// 左半区键列表。
        left: Vec<KeySpec>,

        /// 左半区水平对齐方式。
        left_align: HalfAlign,

        /// 右半区键列表。
        right: Vec<KeySpec>,

        /// 右半区水平对齐方式。
        right_align: HalfAlign,
    },

    /// 底排：左右功能键簇贴两边排布，空格键横跨中缝衔接两者。
    SpanningBottom {
        /// 左侧功能键与逗号簇。
        left: Vec<KeySpec>,

        /// 横跨中缝的空格键规格（实际像素宽按左右剩余区间动态计算）。
        space: KeySpec,

        /// 右侧标点、语言与回车簇。
        right: Vec<KeySpec>,
    },
}
