//! 编辑会话：TSF 不允许直接改文档，要经 `RequestEditSession` 申请，在回调里拿着 edit cookie 写。
//!
//! 必须用异步会话（不带 `TF_ES_SYNC`）：沉浸式应用（Win11 新记事本等）的文本存区隔着进程边界，
//! 同步读写会让 `textinputframework.dll` 访问违例把宿主整个搞崩。回调可能在 `OnKeyDown` 返回之后才跑。

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::Instant;

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::UI::TextServices::{
    ITfContext, ITfEditSession, ITfEditSession_Impl, TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_ES_READWRITE,
};
use windows::core::{Error, Result, implement};

use qingjian_platform::protocol::CaretEdit;

use crate::com::ModuleLock;
use crate::com::composition::{Shared, apply, apply_pair_backspace};
use crate::com::log::{log, slow};
use crate::com::service::SharedClient;

/// 一次性的读写会话：把本次按键的组句更新写进 `context`。
#[implement(ITfEditSession)]
pub(crate) struct UpdateSession {
    /// 目标文档上下文。
    context: ITfContext,

    /// 引擎层：量到光标矩形后报给 Server 摆候选窗口。
    engine: SharedClient,

    /// 组句状态。
    shared: Rc<Shared>,

    /// 本次要落定上屏的文本。
    commit: Option<String>,

    /// 本次组句拼音行；空串表示收起组句。
    preedit: String,

    /// 成对符号要做的光标编辑。
    caret: Option<CaretEdit>,

    /// 申请会话的时刻：到回调开始之间是应用让我们等的时间（异步会话由应用决定何时放行）。
    requested: Instant,

    _lock: ModuleLock,
}

impl ITfEditSession_Impl for UpdateSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        slow("edit session wait", self.requested.elapsed());
        let started = Instant::now();
        // 从框架的 C++ 调进来：panic 不能越过 FFI。
        let result = catch_unwind(AssertUnwindSafe(|| {
            apply(
                &self.shared,
                &self.engine,
                &self.context,
                ec,
                self.commit.as_deref(),
                &self.preedit,
                self.caret,
            )
        }));
        slow("edit session apply", started.elapsed());
        match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                log(&format!("composition update edit session failed: {error}"));
                Err(error)
            }
            Err(_) => {
                log("composition update edit session panicked (caught)");
                Err(Error::from(E_FAIL))
            }
        }
    }
}

/// 请求一个异步读写会话。`Ok` 只说明已受理，写入结果在回调里记日志。
pub(crate) fn request_update(
    context: &ITfContext,
    client_id: u32,
    engine: SharedClient,
    shared: Rc<Shared>,
    commit: Option<String>,
    preedit: String,
    caret: Option<CaretEdit>,
) -> Result<()> {
    let session = UpdateSession {
        context: context.clone(),
        engine,
        shared,
        commit,
        preedit,
        caret,
        requested: Instant::now(),
        _lock: ModuleLock::new(),
    };
    request(context, client_id, session.into(), TF_ES_READWRITE)
}

/// 一次性的退格删除会话（供 `OnPreservedKey(GUID_PAIR_BACKSPACE)` 吃下退格后核对双删或回发原生退格）。
#[implement(ITfEditSession)]
struct PairBackspaceSession {
    context: ITfContext,
    shared: Rc<Shared>,
    pair: (char, char),
    _lock: ModuleLock,
}

impl ITfEditSession_Impl for PairBackspaceSession_Impl {
    fn DoEditSession(&self, ec: u32) -> Result<()> {
        let result = catch_unwind(AssertUnwindSafe(|| {
            apply_pair_backspace(&self.shared, &self.context, ec, self.pair)
        }));
        match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => {
                log(&format!("pair backspace edit session failed: {error}"));
                Err(error)
            }
            Err(_) => {
                log("pair backspace edit session panicked (caught)");
                Err(Error::from(E_FAIL))
            }
        }
    }
}

/// 请求异步读写会话，核对空对并执行退格双删（核对不上时回发原生退格）。
pub(crate) fn request_pair_backspace(
    context: &ITfContext,
    client_id: u32,
    shared: Rc<Shared>,
    pair: (char, char),
) -> Result<()> {
    let session = PairBackspaceSession {
        context: context.clone(),
        shared,
        pair,
        _lock: ModuleLock::new(),
    };
    request(context, client_id, session.into(), TF_ES_READWRITE)
}

/// 异步提交一个编辑会话；会话对象由框架持有到回调跑完。
pub(super) fn request(
    context: &ITfContext,
    client_id: u32,
    session: ITfEditSession,
    flags: TF_CONTEXT_EDIT_CONTEXT_FLAGS,
) -> Result<()> {
    unsafe { context.RequestEditSession(client_id, &session, flags)? }.ok()
}
