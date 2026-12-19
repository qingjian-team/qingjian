//! 双拼多读法的解码结果与最优读法，按键串缓存。

use std::sync::Arc;

use crate::shuangpin::Decoded;

/// 留几段键串：一次查询里要挑读法的只有整段和英文头 / 尾切开后的两三段。
const CAPACITY: usize = 8;

/// 一段键串的全部读法，以及挑过之后的最优读法下标（`None` 是还没挑）。
#[derive(Default)]
pub(in crate::engine) struct MixedReadings {
    entries: Vec<(String, Arc<[Decoded]>, Option<usize>)>,
}

impl MixedReadings {
    pub(in crate::engine) fn readings(&self, keys: &str) -> Option<Arc<[Decoded]>> {
        self.entries
            .iter()
            .find(|(cached, ..)| cached == keys)
            .map(|(_, readings, _)| readings.clone())
    }

    pub(in crate::engine) fn best(&self, keys: &str) -> Option<usize> {
        self.entries
            .iter()
            .find(|(cached, ..)| cached == keys)
            .and_then(|(.., best)| *best)
    }

    pub(in crate::engine) fn insert(&mut self, keys: &str, readings: Arc<[Decoded]>) {
        if self.entries.len() >= CAPACITY {
            self.entries.remove(0);
        }
        self.entries.push((keys.to_owned(), readings, None));
    }

    pub(in crate::engine) fn set_best(&mut self, keys: &str, best: usize) {
        if let Some(entry) = self.entries.iter_mut().find(|(cached, ..)| cached == keys) {
            entry.2 = Some(best);
        }
    }

    pub(in crate::engine) fn clear(&mut self) {
        self.entries.clear();
    }
}
