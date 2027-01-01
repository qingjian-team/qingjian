//! 移动端软键盘与候选条几何布局：逻辑点 × scale → 像素矩形与命中表。

mod action;
mod build;
mod candidate;
mod key;
mod keyboard;
mod metrics;
mod mode;
mod side;
mod side_punct;
mod spec;
mod split;

pub use action::KeyAction;
pub(crate) use build::nine_key::NINE_KEY_SIDE_PUNCT_FULL;
pub use candidate::{CandidateSlot, GlossTone};
pub use key::KeySlot;
pub use key::style::KeyStyle;
pub use keyboard::{KeyboardLayout, STRIP_HEIGHT_PT};
pub use metrics::SurfaceMetrics;
pub use mode::KeyboardMode;
pub use side::SideSlot;
pub(crate) use side_punct::half_of_full;
pub use spec::{LayoutSpec, ThumbSide};
pub use split::{
    SPLIT_AUTO_MIN_WIDTH_PT, SPLIT_GAP_PERCENT_DEFAULT, SPLIT_GAP_PERCENT_MAX,
    SPLIT_GAP_PERCENT_MIN, SplitConfig, SplitMode, supports_split,
};
