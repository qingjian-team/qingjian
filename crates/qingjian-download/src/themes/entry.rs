//! 清单里的一个主题，字段由主题仓库的 `tools/index.py` 按各主题的 `theme.json` 与打好的 `.qjt` 写出。

use serde::Deserialize;

use super::ThemeTag;
use crate::{Author, Install, Item, Repo, Target, is_safe_name, is_safe_rel_path};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ThemeEntry {
    pub id: String,

    pub name: String,

    #[serde(default)]
    pub author: Author,

    #[serde(default)]
    pub license: String,

    #[serde(default)]
    pub description: String,

    pub version: String,

    /// Release 标签，`<id>-v<版本>`。
    pub tag: String,

    /// `.qjt` 的大小。
    pub bytes: u64,

    /// 能正确显示它的最低青简版本。
    #[serde(default)]
    pub min_qingjian: Option<String>,

    /// 锁定的外观，`light` 或 `dark`；没写是两种都有。
    #[serde(default)]
    pub appearance: Option<String>,

    /// 清单里只写原文，译名在读清单时从标签表补上。
    #[serde(skip)]
    pub tags: Vec<ThemeTag>,

    /// 列表上的小封面，`index` 分支里的路径。
    pub cover: String,

    /// 有哪些显示面的截图（`horizontal.webp`、`horizontal-dark.webp`…），在 `index` 分支的 `shots/<id>/` 里。
    #[serde(default)]
    pub screenshots: Vec<String>,
}

impl ThemeEntry {
    /// 名字与路径都能放心拼进本地路径与网址；不合格的不列（清单是远端仓库给的）。
    pub(super) fn safe(&self) -> bool {
        is_safe_name(&self.id)
            && is_safe_name(&self.tag)
            && is_safe_rel_path(&self.cover)
            && self.screenshots.iter().all(|name| is_safe_name(name))
    }

    /// 一张截图在 `index` 分支里的路径；没有这张时为 `None`。
    pub fn screenshot(&self, name: &str) -> Option<String> {
        self.screenshots
            .iter()
            .any(|have| have == name)
            .then(|| format!("shots/{}/{name}", self.id))
    }

    /// 下好的主题包放在下载目录的哪里。
    pub fn package(&self) -> String {
        format!("themes/{}.qjt", self.id)
    }

    pub fn target(&self) -> Target {
        Target {
            item: Item::Theme(self.id.clone()),
            repo: Repo::Themes,
            tag: self.tag.clone(),
            install: Install::File {
                dest: self.package(),
            },
        }
    }
}
