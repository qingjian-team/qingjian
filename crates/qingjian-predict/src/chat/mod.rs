//! 一问一答的决策部分，不联网：拼请求体、按接口的报错改写重发、从响应里取正文、解析回复。
//!
//! 桌面与安卓的 [`ChatClient`](crate) 用 reqwest 收发，iOS 键盘扩展用系统 `URLSession` 收发，
//! 收发之外的规则都在这里，各端同一份：
//! - [`ChatPolicy`]：一个服务的请求规则，记住这个服务拒过的参数与回复格式，同一服务的后续请求直接用兼容写法；
//! - [`ChatAttempt`]：一次请求，被拒后由 [`ChatPolicy::retry`] 改写，改不了就是真失败；
//! - [`ApiFailure`]：接口报错的中立形状，HTTP 状态码加响应原文就能造出来；
//! - [`ReplyError`]：响应收到了却没有正文。

mod attempt;
mod failure;
mod headers;
mod parameters;
mod parse;
mod policy;
mod reply_error;

pub use attempt::ChatAttempt;
pub use failure::ApiFailure;
pub use headers::extra_headers;
pub use parse::{gloss_reply, prediction_reply};
pub use policy::ChatPolicy;
pub use reply_error::ReplyError;
