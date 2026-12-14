//! 验证码识别结果，保留数字与是否有明确上下文，供各平台决定提示和历史记录。

use serde::Serialize;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Code {
    pub code: String,

    /// 有「验证码」等标签；裸数字也能提示，但不能据此排除剪贴板历史。
    pub contextual: bool,
}
