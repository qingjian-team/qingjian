//! 一次请求为什么作罢，宿主据此给用户看的提示。

/// 一次请求为什么作罢。数值经 C ABI 交给宿主（`qj_chat_failure`），宿主按它给提示。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum CallFailure {
    /// 密钥无效、余额不足或没有权限（HTTP 401–403）。
    Account = 1,

    /// 其他 HTTP 错误，或没收到响应（超时、断网）。
    Http = 2,

    /// 收到了响应却没有正文。
    Empty = 3,

    /// 没有正文且回复因长度截断：模型开着思考，额度花在思考上了。
    BudgetExhausted = 4,

    /// 有正文但解析不出要的结果。
    Unreadable = 5,
}
