//! 分体键盘单行键位描述。

use super::HalfAlign;
use crate::layout::KeyAction;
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

impl SplitRow {
    /// 将标准底排按唯一的空格键拆分为「左功能簇 + 贯通空格 + 右功能簇」。
    pub(in crate::layout) fn spanning_from_row(mut row: Vec<KeySpec>) -> Self {
        let idx = row
            .iter()
            .position(|k| matches!(k.action, KeyAction::Space))
            .expect("split bottom row must contain KeyAction::Space");
        let mut right = row.split_off(idx);
        let space = right.remove(0);
        Self::SpanningBottom {
            left: row,
            space,
            right,
        }
    }
}
