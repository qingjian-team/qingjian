//! 主题给模式格换的字。

use serde::Deserialize;

use crate::renderer::StatusMode;

/// 各输入状态显示什么字；没写的用壳给的（中 / 英 / 越 / 注）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct StatusLabels {
    chinese: Option<String>,

    english: Option<String>,

    vietnamese: Option<String>,

    zhuyin: Option<String>,
}

impl StatusLabels {
    /// 有几种状态。
    pub(crate) const COUNT: usize = 4;

    pub(crate) fn get(&self, mode: StatusMode) -> Option<&str> {
        match mode {
            StatusMode::Chinese => &self.chinese,
            StatusMode::English => &self.english,
            StatusMode::Vietnamese => &self.vietnamese,
            StatusMode::Zhuyin => &self.zhuyin,
        }
        .as_deref()
    }

    /// 写了的各个字。
    pub(crate) fn written(&self) -> impl Iterator<Item = &str> {
        [&self.chinese, &self.english, &self.vietnamese, &self.zhuyin]
            .into_iter()
            .filter_map(|label| label.as_deref())
    }
}
