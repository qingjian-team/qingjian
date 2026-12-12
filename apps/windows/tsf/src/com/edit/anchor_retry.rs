//! 补报候选窗位置：组句刚起的那一拍量不到可信矩形时（Firefox 返回 `TS_E_NOLAYOUT`、
//! AutoCAD 返回屏幕角的高 0 矩形），由轮询定时器隔一拍（80 ms）开只读会话重测一次并重发位置，
//! 这时布局通常已算完（#167）。
//!
//! 只做「测量 + 发位置」：只读会话里不改文档，也不碰进程内候选窗（那个由下一次按键创建），
//! 避免在应用自己的编辑会话里做窗口操作。

use std::rc::Rc;

use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, TF_ES_READ,
};
use windows::core::{Result, implement};

use crate::com::composition::Shared;
use crate::com::log::log;
use crate::com::service::SharedClient;

use super::anchor::{caret_rect, measured_rect, plausible};

/// 一次只读的重测会话。
#[implement(ITfEditSession)]
pub(crate) struct AnchorRetry {
    /// 目标文档上下文。
    context: ITfContext,

    /// 引擎层：量到之后重发位置。
    engine: SharedClient,

    /// 组句状态：读组句范围、记下新锚点。
    shared: Rc<Shared>,
}

impl ITfEditSession_Impl for AnchorRetry_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        // 已经有别的拍量到了，或新一键已经开始：本拍无需重试。
        if !self.shared.anchor_retry() {
            return Ok(());
        }
        // 组句已结束（上屏或应用终止）则不再补报；标记随 `end_composing` 一并清掉。
        let measured = match self.shared.composition() {
            Some(composition) => {
                let Ok(range) = (unsafe { composition.GetRange() }) else {
                    return Ok(());
                };
                measured_rect(&self.context, ec, &range)
            }
            None if self.shared.composing() => caret_rect(&self.context, ec),
            None => None,
        };
        let Some(rect) = measured.filter(|rect| plausible(*rect)) else {
            return Ok(());
        };
        self.shared.set_anchor(Some(rect));
        self.shared.set_anchor_retry(false);
        log(&format!(
            "候选锚点 来源=补报 rect=({},{},{},{})",
            rect.left, rect.top, rect.right, rect.bottom
        ));
        if let Ok(mut guard) = self.engine.try_borrow_mut()
            && let Some(client) = guard.as_mut()
            && let Err(error) = client.position_candidates(rect)
        {
            log(&format!("补报候选位置失败: {error}"));
        }
        Ok(())
    }
}

/// 申请一个只读会话补测一次；`Ok` 只说明已受理。
pub(crate) fn request_anchor_retry(
    context: &ITfContext,
    client_id: u32,
    engine: SharedClient,
    shared: Rc<Shared>,
) -> Result<()> {
    let session = AnchorRetry {
        context: context.clone(),
        engine,
        shared,
    };
    super::update::request(context, client_id, session.into(), TF_ES_READ)
}
