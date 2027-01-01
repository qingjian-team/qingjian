//! 全拼相邻错位纠错的提示：右侧已格式化文本与组句期采用的组合键。

use serde::{Deserialize, Serialize};

use crate::config::KeyCombo;

/// 相邻错位纠错提示（例如把 `ni'hao` 里敲反的相邻字母提示改回正确整句）。
///
/// `label` 是已经格式化好的文本，放在拼音行右侧显示；与整句补全
/// [`Frame::sentence`](super::Frame::sentence) 同时存在时优先显示换位提示。
/// `key` 是组句期采用这条提示的组合键，由 Server 按配置下发；TSF 只在提示存在时
/// 把它登记为组句期保留键，不改 Tab / 空格 / 回车的上屏键。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransposeHint {
    /// 已格式化的拼音右侧提示文本。
    pub label: String,

    /// 采用这条提示的组合键。
    pub key: KeyCombo,
}
