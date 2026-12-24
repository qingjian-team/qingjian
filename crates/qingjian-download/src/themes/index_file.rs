//! `index.json` 本身：清单格式版本、标签的译名与各个主题。

use std::collections::HashMap;

use serde::Deserialize;

use super::{ThemeEntry, ThemeTag};
use crate::DownloadError;

/// 这一版青简读得懂的清单格式；主题仓库改了清单的写法就加一，旧青简提示更新。
const INDEX_FORMAT: u32 = 1;

#[derive(Debug, Deserialize)]
pub(super) struct IndexFile {
    format: u32,

    /// 标签原文 → 语言标签 → 译名。
    #[serde(default)]
    tags: HashMap<String, HashMap<String, String>>,

    themes: Vec<Listed>,
}

#[derive(Debug, Deserialize)]
struct Listed {
    #[serde(flatten)]
    entry: ThemeEntry,

    #[serde(default)]
    tags: Vec<String>,
}

impl IndexFile {
    pub(super) fn parse(bytes: &[u8]) -> Result<Vec<ThemeEntry>, DownloadError> {
        let file: Self = serde_json::from_slice(bytes)
            .map_err(|error| DownloadError::BadIndex(error.to_string()))?;
        if file.format != INDEX_FORMAT {
            return Err(DownloadError::IndexTooNew);
        }
        let labels = file.tags;
        Ok(file
            .themes
            .into_iter()
            .filter(|listed| listed.entry.safe())
            .map(|listed| ThemeEntry {
                tags: listed
                    .tags
                    .into_iter()
                    .map(|name| ThemeTag {
                        labels: labels.get(&name).cloned().unwrap_or_default(),
                        name,
                    })
                    .collect(),
                ..listed.entry
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Install;

    #[test]
    fn reads_entries_and_translates_tags() {
        let text = r#"{
  "format": 1,
  "tags": {"温暖": {"en": "Warm", "ja": "暖かい"}},
  "themes": [
    {"id": "dawn", "name": "晨曦", "author": {"name": "青简", "url": null}, "license": "GPL-3.0-or-later",
     "description": "破晓", "version": "0.1.0", "tag": "dawn-v0.1.0", "bytes": 27000, "min_qingjian": "0.4.2",
     "appearance": null, "tags": ["温暖", "自造"], "cover": "covers/dawn.webp",
     "screenshots": ["horizontal.webp", "horizontal-dark.webp"], "later_field": 1},
    {"id": "../evil", "name": "x", "version": "1.0.0", "tag": "evil-v1.0.0", "bytes": 1, "cover": "covers/x.webp"},
    {"id": "evil", "name": "x", "version": "1.0.0", "tag": "evil-v1.0.0", "bytes": 1, "cover": "../../x.webp"}
  ]
}"#;
        let themes = IndexFile::parse(text.as_bytes()).unwrap();
        assert_eq!(themes.len(), 1);
        let dawn = &themes[0];
        assert_eq!(dawn.min_qingjian.as_deref(), Some("0.4.2"));
        let english: Vec<&str> = dawn.tags.iter().map(|tag| tag.label("en")).collect();
        assert_eq!(english, ["Warm", "自造"]);
        assert_eq!(
            dawn.screenshot("horizontal-dark.webp").as_deref(),
            Some("shots/dawn/horizontal-dark.webp")
        );
        assert_eq!(dawn.screenshot("panel.webp"), None);
        assert_eq!(
            dawn.target().install,
            Install::File {
                dest: "themes/dawn.qjt".to_owned()
            }
        );
    }

    #[test]
    fn rejects_unknown_index_format() {
        assert!(IndexFile::parse(br#"{"format": 2, "themes": []}"#).is_err());
        assert!(IndexFile::parse(b"not json").is_err());
    }
}
