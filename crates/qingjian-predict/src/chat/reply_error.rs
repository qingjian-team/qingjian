//! 响应收到了却没有正文。

use thiserror::Error;

/// 响应收到了却没有正文。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ReplyError {
    #[error("API returned no usable content")]
    Empty,

    /// 正文为空且回复因长度截断：模型开着思考，输出额度花在思考上了。
    #[error("API reply was cut off before any content (output budget spent on reasoning)")]
    BudgetExhausted,
}
