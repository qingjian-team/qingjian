//! 九宫格流式查词的收集器：边遍历词库边把命中分成常规词与首音节单字两桶，各自按预选键压到有界大小。

use crate::engine::MAX_CANDIDATES;
use crate::ranking::{PreselectKey, Scored};

/// 九宫格流式查词单桶压缩阈值：达到该条数即原地按 `PreselectKey` 压回目标容量，
/// 避免单键大前缀（如 `9` 覆盖 `w/x/y/z` 数十万词条）分配数十 MB 临时堆触发 iOS `.appex` Jetsam。
const NINE_KEY_COMPACT_AT: usize = 2048;

/// 九宫格流式查词收集器：按多音节规则边遍历边分流常规词与首音节单字，
/// 并复用同一 `scratch` 缓冲原地预选，内存上界恒定在 ~200 KB 内。
pub(super) struct NineKeyCollector<'a> {
    scored: Vec<Scored<'a>>,
    singles: Vec<Scored<'a>>,
    scratch: Vec<(PreselectKey, Scored<'a>)>,
    multi_syllable: bool,
    lattice_end: usize,
    scored_keep: usize,
    single_keep: usize,
}

impl<'a> NineKeyCollector<'a> {
    pub(super) fn new(multi_syllable: bool, lattice_end: usize, single_limit: usize) -> Self {
        Self {
            scored: Vec::new(),
            singles: Vec::new(),
            scratch: Vec::new(),
            multi_syllable,
            lattice_end,
            scored_keep: MAX_CANDIDATES.saturating_mul(2),
            single_keep: single_limit.saturating_mul(2),
        }
    }

    pub(super) fn push(&mut self, item: Scored<'a>) {
        if self.multi_syllable
            && item.coverage < self.lattice_end
            && item.hit.text.chars().count() == 1
        {
            self.singles.push(item);
            if self.singles.len() >= NINE_KEY_COMPACT_AT {
                compact_bucket(&mut self.singles, &mut self.scratch, self.single_keep);
            }
        } else {
            self.scored.push(item);
            if self.scored.len() >= NINE_KEY_COMPACT_AT {
                compact_bucket(&mut self.scored, &mut self.scratch, self.scored_keep);
            }
        }
    }

    pub(super) fn finish(mut self) -> (Vec<Scored<'a>>, Vec<Scored<'a>>) {
        if self.scored.len() > self.scored_keep.saturating_mul(2) {
            compact_bucket(&mut self.scored, &mut self.scratch, self.scored_keep);
        }
        if self.singles.len() > self.single_keep.saturating_mul(2) {
            compact_bucket(&mut self.singles, &mut self.scratch, self.single_keep);
        }
        (self.scored, self.singles)
    }
}

fn compact_bucket<'a>(
    items: &mut Vec<Scored<'a>>,
    scratch: &mut Vec<(PreselectKey, Scored<'a>)>,
    keep: usize,
) {
    if items.len() <= keep {
        return;
    }
    scratch.clear();
    scratch.extend(items.drain(..).map(|item| (item.preselect_key(), item)));
    scratch.select_nth_unstable_by(keep, |a, b| b.0.cmp(&a.0));
    scratch.truncate(keep);
    items.extend(scratch.drain(..).map(|(_, item)| item));
}
