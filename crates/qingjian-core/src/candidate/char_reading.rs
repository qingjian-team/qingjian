//! 错音容错候选里的单个错字正音标注。

use serde::{Deserialize, Serialize};

/// 候选中一个读错字的字符位置与规范带调读音。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CharReading {
    /// 读错字在候选词中的字符位置（0-based）。
    pub index: usize,

    /// 该字的规范带调拼音（如 `wàn`、`pián`）。
    pub reading: String,
}
