//! 状态条模式格表示的输入状态。

/// 主题按它换显示的字（`status_bar.labels`）；缺省的字由壳给。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusMode {
    Chinese,

    English,

    Vietnamese,

    /// 中文，开着大千注音。
    Zhuyin,
}
