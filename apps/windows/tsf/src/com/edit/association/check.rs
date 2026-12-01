//! 在读编辑会话中检查词语联想锚点。

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, TF_ES_READ,
};
use windows::core::{Result, implement};

use crate::com::composition::Shared;

/// 定期检查应用是否移动了插入点或改动了锚点文本。
#[implement(ITfEditSession)]
struct AssociationCheck {
    context: ITfContext,

    shared: Rc<Shared>,

    request: u64,
}

impl ITfEditSession_Impl for AssociationCheck_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        if catch_unwind(AssertUnwindSafe(|| {
            self.shared
                .finish_association_check(&self.context, ec, self.request);
        }))
        .is_err()
        {
            if !self.shared.is_private() {
                crate::com::log::log("association anchor check panicked");
            }
            self.shared.cancel_association_check(self.request);
            self.shared.end_composing();
        }
        Ok(())
    }
}

pub(crate) fn request_association_check(context: &ITfContext, client_id: u32, shared: Rc<Shared>) {
    let Some(request) = shared.start_association_check() else {
        return;
    };
    let session = AssociationCheck {
        context: context.clone(),
        shared: shared.clone(),
        request,
    };
    if super::super::update::request(context, client_id, session.into(), TF_ES_READ).is_err() {
        shared.cancel_association_check(request);
        shared.end_composing();
    }
}
