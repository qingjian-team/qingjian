//! Windows 词语联想的上屏请求。

use serde::{Deserialize, Serialize};

/// 与一次异步文档写入绑定的请求标识。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssociationIntent {
    /// 本次写入的唯一序号。
    pub request: u64,

    /// 后缀上屏时需要匹配的上一段锚点；普通形码词上屏时为空。
    pub anchor: Option<u64>,
}
