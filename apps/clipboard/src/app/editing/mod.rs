//! [`Editing`]：正在编辑的内容。

mod target;

use bamboo_slip::TextEdit;

pub use target::EditTarget;

/// 正在编辑的一条草稿。
pub struct Editing {
    pub target: EditTarget,

    pub text: TextEdit,
}
