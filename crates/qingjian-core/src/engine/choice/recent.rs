//! 最近几次纠正选出的单字（没要首选、挑了别的字），按输入串记（只在内存里）：刚连着挑几次的字下次先出，不用等长期次数追上来。

use std::collections::{HashMap, VecDeque};

/// 每个输入串留最近这么多次纠正。
const PICKS_PER_KEYS: usize = 6;

/// 记了这么多个输入串就整个清掉重来，内存有上限。
const MAX_KEYS: usize = 4096;

/// 按输入串记的最近纠正。
#[derive(Debug, Default)]
pub(in crate::engine) struct RecentPicks {
    by_keys: HashMap<String, VecDeque<String>>,
}

impl RecentPicks {
    /// 记一次：`keys` 下上屏了 `text`。
    pub(in crate::engine) fn note(&mut self, keys: &str, text: &str) {
        if self.by_keys.len() >= MAX_KEYS && !self.by_keys.contains_key(keys) {
            self.by_keys.clear();
        }
        let picks = self.by_keys.entry(keys.to_owned()).or_default();
        picks.push_back(text.to_owned());
        if picks.len() > PICKS_PER_KEYS {
            picks.pop_front();
        }
    }

    /// `keys` 下最近几次里 `text` 占了几次。
    pub(in crate::engine) fn count(&self, keys: &str, text: &str) -> usize {
        self.by_keys
            .get(keys)
            .map_or(0, |picks| picks.iter().filter(|t| *t == text).count())
    }

    /// 撤回一次（上屏后马上删掉重选）：去掉 `keys` 下最近的那次 `text`。
    pub(in crate::engine) fn unnote(&mut self, keys: &str, text: &str) {
        if let Some(picks) = self.by_keys.get_mut(keys)
            && let Some(at) = picks.iter().rposition(|t| t == text)
        {
            picks.remove(at);
        }
    }

    /// 删词时一并忘掉。
    pub(in crate::engine) fn forget(&mut self, text: &str) {
        for picks in self.by_keys.values_mut() {
            picks.retain(|t| t != text);
        }
    }

    /// `keys` 下记过没有。
    pub(in crate::engine) fn has(&self, keys: &str) -> bool {
        self.by_keys.contains_key(keys)
    }
}
