//! 编辑会话：TSF 不允许直接改文档，要经 `RequestEditSession` 申请、在回调里拿着 edit cookie 读写。
//! 写组句 / 上屏在 [`update`]，读选区（翻译选中文字）在 [`selection`]，读光标前文与输入框私密判定（本地整句模型 / 密码框）在 [`surrounding`]，候选窗口的定位锚点在 [`anchor`]，锚点补报在 [`anchor_retry`]，系统界面宿主里的锚点在 [`host_anchor`]。

mod anchor;
mod anchor_retry;
mod host_anchor;
mod selection;
mod surrounding;
mod update;

pub(crate) use self::anchor::{
    AnchorSource, caret_rect, measured_rect, mouse_screen_rect, pick_anchor, plausible,
};
pub(crate) use self::anchor_retry::request_anchor_retry;
pub(crate) use self::host_anchor::{estimated_rect, immersive_window, inside_host};
pub(crate) use self::selection::request_selection;
pub(crate) use self::surrounding::{InputContext, input_context, surrounding_to_report};
pub(crate) use self::update::{request_pair_backspace, request_update};
