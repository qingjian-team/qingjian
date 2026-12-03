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

    /// 简拼输入下最近选过的中文词（`kn` → 可能），按输入串记，跟上面分开：
    /// 上面那张是「没要首选的单字」，这张是「简拼连选同一个词的意图」，混在一起会互相挤掉。
    abbrev: HashMap<String, VecDeque<String>>,
}

impl RecentPicks {
    /// 记一次：`keys` 下上屏了 `text`。
    pub(in crate::engine) fn note(&mut self, keys: &str, text: &str) {
        push(&mut self.by_keys, keys, text);
    }

    /// `keys` 下最近几次里 `text` 占了几次。
    pub(in crate::engine) fn count(&self, keys: &str, text: &str) -> usize {
        count(&self.by_keys, keys, text)
    }

    /// `keys` 下记过没有。
    pub(in crate::engine) fn has(&self, keys: &str) -> bool {
        self.by_keys.contains_key(keys)
    }

    /// 撤回一次纠正。
    pub(in crate::engine) fn unnote(&mut self, keys: &str, text: &str) {
        unnote(&mut self.by_keys, keys, text);
    }

    /// 记一次简拼选择：`keys` 下上屏了 `text`。
    pub(in crate::engine) fn note_abbrev(&mut self, keys: &str, text: &str) {
        push(&mut self.abbrev, keys, text);
    }

    /// `keys` 下**最近连续**选了几次 `text`（只有最后一笔就是它才算）。
    pub(in crate::engine) fn abbrev_streak(&self, keys: &str, text: &str) -> usize {
        self.abbrev.get(keys).map_or(0, |picks| {
            picks.iter().rev().take_while(|t| *t == text).count()
        })
    }

    /// 撤回一次简拼选择。
    pub(in crate::engine) fn unnote_abbrev(&mut self, keys: &str, text: &str) {
        unnote(&mut self.abbrev, keys, text);
    }

    /// 删词时一并忘掉（单字纠正与简拼选择都清）。
    pub(in crate::engine) fn forget(&mut self, text: &str) {
        forget(&mut self.by_keys, text);
        forget(&mut self.abbrev, text);
    }
}

/// 往一张表里记一次，超过上限先清整张（两张表同一套上限）。
fn push(table: &mut HashMap<String, VecDeque<String>>, keys: &str, text: &str) {
    if table.len() >= MAX_KEYS && !table.contains_key(keys) {
        table.clear();
    }
    let picks = table.entry(keys.to_owned()).or_default();
    picks.push_back(text.to_owned());
    if picks.len() > PICKS_PER_KEYS {
        picks.pop_front();
    }
}

fn count(table: &HashMap<String, VecDeque<String>>, keys: &str, text: &str) -> usize {
    table
        .get(keys)
        .map_or(0, |picks| picks.iter().filter(|t| *t == text).count())
}

fn unnote(table: &mut HashMap<String, VecDeque<String>>, keys: &str, text: &str) {
    if let Some(picks) = table.get_mut(keys)
        && let Some(at) = picks.iter().rposition(|t| t == text)
    {
        picks.remove(at);
    }
}

fn forget(table: &mut HashMap<String, VecDeque<String>>, text: &str) {
    for picks in table.values_mut() {
        picks.retain(|t| t != text);
    }
}
