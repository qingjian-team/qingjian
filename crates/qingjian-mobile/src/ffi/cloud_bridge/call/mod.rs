//! 交给宿主收发的一次请求：Rust 给请求体，宿主把 HTTP 状态码与响应原文交回，
//! 收下结果、改写重发还是作罢都由 `qingjian_predict::chat` 的规则决定。

mod chat_call;
mod failure;
mod request;
mod shared_policy;
mod step;

pub(crate) use chat_call::ChatCall;
pub(crate) use failure::CallFailure;
pub(crate) use request::CallRequest;
pub(crate) use shared_policy::shared_policy;
pub(crate) use step::CallStep;
