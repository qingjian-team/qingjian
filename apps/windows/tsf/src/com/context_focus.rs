//! 线程管理器事件：同一线程里文档 / 输入框焦点切换（切标签页、点地址栏等）不会触发线程焦点通知，
//! 但会触发 `ITfThreadMgrEventSink::OnSetFocus`。这里把新聚焦的顶层上下文交给 service，
//! 让旧上下文的组句和候选窗及时收尾。

use windows::Win32::UI::TextServices::{
    ITfContext, ITfDocumentMgr, ITfSource, ITfThreadMgr, ITfThreadMgrEventSink,
    ITfThreadMgrEventSink_Impl,
};
use windows::core::{Interface, Ref, Result, implement};

use super::ModuleLock;

#[implement(ITfThreadMgrEventSink)]
struct ContextFocusSink {
    _lock: ModuleLock,
}

impl ITfThreadMgrEventSink_Impl for ContextFocusSink_Impl {
    fn OnInitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    fn OnUninitDocumentMgr(&self, _pdim: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }

    fn OnSetFocus(
        &self,
        pdimfocus: Ref<ITfDocumentMgr>,
        _pdimprevfocus: Ref<ITfDocumentMgr>,
    ) -> Result<()> {
        let context = pdimfocus
            .ok()
            .ok()
            .and_then(|document| unsafe { document.GetTop() }.ok());
        super::service::on_context_focus(context);
        Ok(())
    }

    fn OnPushContext(&self, _pic: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }

    fn OnPopContext(&self, _pic: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }
}

/// 挂上线程管理器事件通知，返回 `(source, cookie)` 供 [`unadvise`]。
pub(super) fn advise(thread_mgr: &ITfThreadMgr) -> Result<(ITfSource, u32)> {
    let source: ITfSource = thread_mgr.cast()?;
    let sink: ITfThreadMgrEventSink = ContextFocusSink {
        _lock: ModuleLock::new(),
    }
    .into();
    let cookie = unsafe { source.AdviseSink(&ITfThreadMgrEventSink::IID, &sink)? };
    Ok((source, cookie))
}

pub(super) fn unadvise(source: &ITfSource, cookie: u32) {
    let _ = unsafe { source.UnadviseSink(cookie) };
}
