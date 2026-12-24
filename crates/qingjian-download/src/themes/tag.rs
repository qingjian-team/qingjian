//! 主题的风格标签：主题里写的中文，加主题仓库 `tags.json` 给的各语言译名。

use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeTag {
    /// 主题里写的原文，也是筛选时认的名字。
    pub name: String,

    /// 语言标签（`en`、`zh-Hant`）→ 译名；标签表里没有的主题标签是空的。
    pub(super) labels: HashMap<String, String>,
}

impl ThemeTag {
    /// 按界面语言写，没有译名时写原文。
    pub fn label(&self, language: &str) -> &str {
        self.labels.get(language).unwrap_or(&self.name)
    }
}
