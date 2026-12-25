//! 字族表的一条在当前字体库里挑中的字族名。

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ResolvedFamily {
    /// `None` 用界面字体。
    pub(super) main: Option<String>,

    /// 拉丁字母与数字单独用的字族；`None` 不分开。
    pub(super) latin: Option<String>,
}
