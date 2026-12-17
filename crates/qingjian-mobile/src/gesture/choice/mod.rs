//! 自绘长按选择气泡：支持横排（九宫格字母数字、字母变体、候选译词）
//! 与竖排（语言键切换中文 / English / 日本語），直接绘制在 `KeyboardSurface` 顶层并走脏矩形增量刷新。

mod item;
mod kind;
mod popup;

pub use item::ChoiceItem;
pub use kind::ChoiceKind;
pub use popup::{ActiveChoicePopup, ChoicePopupSig};
