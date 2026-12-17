//! 宿主交回一次响应后的下一步。

use crate::ffi::cloud_bridge::call::failure::CallFailure;

/// 宿主交回一次响应后的下一步。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CallStep {
    /// 收到正文（已剥掉代码块围栏），交给调用方解析。
    Done(String),

    /// 接口拒了一个可以改写的地方，请求体已改好，原样再发一次。
    Resend,

    /// 作罢。
    Failed(CallFailure),
}
