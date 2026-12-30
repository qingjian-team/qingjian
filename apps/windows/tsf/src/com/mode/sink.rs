//! 反向同步：监听「输入法开 / 关」（系统 Ctrl + Space）compartment，变了让 service 跟着改中英模式。
//! 回调里只读不写；自己写触发的那次读回与当前相同，service 里忽略。

use windows::Win32::Foundation::E_POINTER;
use windows::Win32::UI::TextServices::{
    GUID_COMPARTMENT_KEYBOARD_OPENCLOSE, ITfCompartmentEventSink, ITfCompartmentEventSink_Impl,
    ITfSource, ITfThreadMgr,
};
use windows::core::{GUID, Interface, Result, implement};

use crate::com::ModuleLock;
use crate::com::log::log;
use crate::com::service;

#[implement(ITfCompartmentEventSink)]
struct SystemModeSink {
    _lock: ModuleLock,
}

impl ITfCompartmentEventSink_Impl for SystemModeSink_Impl {
    fn OnChange(&self, rguid: *const GUID) -> Result<()> {
        if rguid.is_null() {
            return Err(E_POINTER.into());
        }
        if unsafe { *rguid } == GUID_COMPARTMENT_KEYBOARD_OPENCLOSE {
            service::on_keyboard_open_changed();
        }
        Ok(())
    }
}

/// 挂上的回调（source + cookie），停用时 [`unadvise`]。
pub(crate) type Advice = (ITfSource, u32);

/// 挂不上只记日志：系统 Ctrl + Space 不起作用，别的切换入口照常。
pub(crate) fn advise(thread_mgr: &ITfThreadMgr) -> Option<Advice> {
    try_advise(thread_mgr)
        .map_err(|error| log(&format!("advising keyboard open/close failed: {error}")))
        .ok()
}

fn try_advise(thread_mgr: &ITfThreadMgr) -> Result<Advice> {
    let sink: ITfCompartmentEventSink = SystemModeSink {
        _lock: ModuleLock::new(),
    }
    .into();
    let source: ITfSource = super::openclose_compartment(thread_mgr)?.cast()?;
    let cookie = unsafe { source.AdviseSink(&ITfCompartmentEventSink::IID, &sink)? };
    Ok((source, cookie))
}

pub(crate) fn unadvise((source, cookie): Advice) {
    let _ = unsafe { source.UnadviseSink(cookie) };
}
