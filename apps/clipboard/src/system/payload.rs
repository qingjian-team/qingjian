//! [`Payload`]：要写回系统剪贴板的一条内容。

use qingjian_clipboard::{ClipFormat, ClipKind};

/// 要写回系统剪贴板的一条内容。
pub struct Payload {
    pub kind: ClipKind,

    pub text: String,

    pub formats: Vec<ClipFormat>,

    /// 只放在本机：不让系统的通用剪贴板、云剪贴板再传给别的设备。同步收到的内容要这样写，
    /// 否则来源设备会当成新复制的又同步过来，来回循环。
    pub local_only: bool,
}
