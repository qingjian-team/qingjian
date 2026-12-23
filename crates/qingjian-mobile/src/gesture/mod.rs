//! 多点触控手势与键盘交互状态机（双指重叠防丢键、上滑角标、删键上滑清空、空格移光标、滑行轨迹、Shift 双击锁定、退格连删、候选条滑动）。

mod action;
mod choice;
mod config;
mod outcome;
mod pointer;
mod shift;
mod spatial;
mod tracker;

pub use action::GestureAction;
pub(crate) use action::{letter_down_edit_action, letter_down_edit_label};
pub use choice::{ActiveChoicePopup, ChoiceItem, ChoiceKind, ChoicePopupSig};
pub use config::GestureConfig;
pub use outcome::TouchOutcome;
#[cfg(test)]
pub use pointer::DragLedger;
pub use pointer::FlickDir;
pub use shift::ShiftState;
pub use tracker::GestureTracker;
