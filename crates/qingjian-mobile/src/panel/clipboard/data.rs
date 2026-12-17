//! 剪贴板面板用到的条目快照：剪贴板历史与常用语。

use crate::panel::clipboard::clip_card::ClipCard;
use crate::panel::clipboard::phrase_card::PhraseCard;
use qingjian_learning::{ClipboardHistory, DEFAULT_GROUP, PhraseBook};
use std::path::Path;

/// 剪贴板与常用语面板共享的缓存快照。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClipboardData {
    /// 剪贴板历史条目（新的在前）。
    pub clips: Vec<ClipCard>,

    /// 常用语全部分组名。
    pub groups: Vec<String>,

    /// 常用语全量条目。
    pub phrases: Vec<PhraseCard>,
}

impl ClipboardData {
    /// 从用户目录加载最新剪贴板与常用语快照；`clip_limit > 0` 时按上限裁切展示条数。
    pub fn load(user_dir: Option<&Path>, clip_limit: usize) -> Self {
        let Some(dir) = user_dir else {
            return Self {
                clips: Vec::new(),
                groups: vec![DEFAULT_GROUP.to_owned()],
                phrases: Vec::new(),
            };
        };
        let history = ClipboardHistory::open(dir);
        let mut clips: Vec<ClipCard> = history
            .entries()
            .iter()
            .map(|entry| ClipCard {
                text: entry.text.clone(),
                image_path: history
                    .image_path(entry)
                    .map(|p| p.to_string_lossy().into_owned()),
            })
            .collect();
        if clip_limit > 0 && clips.len() > clip_limit {
            clips.truncate(clip_limit);
        }
        let book = PhraseBook::open(dir);
        let mut groups = book.groups();
        if groups.is_empty() {
            groups.push(DEFAULT_GROUP.to_owned());
        }
        let phrases = book
            .phrases()
            .iter()
            .enumerate()
            .map(|(global_index, item)| PhraseCard {
                global_index,
                text: item.text.clone(),
                group: item.group.clone(),
                code: item.code.clone(),
            })
            .collect();
        Self {
            clips,
            groups,
            phrases,
        }
    }

    /// 按当前选中的分组下标过滤常用语列表。
    pub fn phrases_in_group(&self, group_idx: usize) -> Vec<&PhraseCard> {
        let group = self
            .groups
            .get(group_idx)
            .map(String::as_str)
            .unwrap_or(DEFAULT_GROUP);
        self.phrases
            .iter()
            .filter(|item| item.group == group)
            .collect()
    }
}
