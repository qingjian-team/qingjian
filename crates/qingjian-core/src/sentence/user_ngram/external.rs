//! 个人 n-gram 与外部数据的往来：删词前留档与还原、导入合并与撤销、多进程同步。

use foldhash::{HashMap, HashMapExt};

use super::UserNgram;

/// 与某个词相关的全部个人 n-gram 转移快照，供撤销删除时完整还原。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WordTransitions {
    pub pairs: Vec<(String, String, u32)>,

    pub triples: Vec<(String, String, String, u32)>,
}

impl WordTransitions {
    pub fn is_empty(&self) -> bool {
        self.pairs.is_empty() && self.triples.is_empty()
    }
}

/// 同一条在内存与磁盘上的次数怎么合：对方没动过就用自己的，少了（撤销导入、跳过降次）就跟着减同样多，多了取大的。
pub fn merge_synced_count(ours: u32, theirs: u32, synced: Option<u32>) -> u32 {
    match synced {
        Some(synced) if theirs <= synced => ours.saturating_sub(synced - theirs).max(1),
        _ => ours.max(theirs),
    }
}

impl UserNgram {
    /// 清空全部转移记录。
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// 导出与 `word` 相关的所有二元与三元转移（无论出现在前词、前二词还是后词），供删除前留档。
    pub fn snapshot_word(&self, word: &str) -> WordTransitions {
        let mut pairs = Vec::new();
        for (previous, next) in &self.pairs {
            for (following, &count) in next {
                if previous == word || following == word {
                    pairs.push((previous.clone(), following.clone(), count));
                }
            }
        }
        let mut triples = Vec::new();
        for (earlier, by_previous) in &self.triples {
            for (previous, next) in by_previous {
                for (following, &count) in next {
                    if earlier == word || previous == word || following == word {
                        triples.push((earlier.clone(), previous.clone(), following.clone(), count));
                    }
                }
            }
        }
        WordTransitions { pairs, triples }
    }

    /// 把之前 [`Self::snapshot_word`] 拍下的若干份转移一次合并回来（每条取较大值，重复还原幂等）。
    pub fn restore_words<'a>(&mut self, saved: impl IntoIterator<Item = &'a WordTransitions>) {
        let mut pairs = std::mem::take(&mut self.pairs);
        let mut triples = std::mem::take(&mut self.triples);
        for saved in saved {
            for (previous, following, count) in &saved.pairs {
                if *count == 0 {
                    continue;
                }
                let slot = pairs
                    .entry(previous.clone())
                    .or_default()
                    .entry(following.clone())
                    .or_insert(0);
                *slot = (*slot).max(*count);
            }
            for (earlier, previous, following, count) in &saved.triples {
                if *count == 0 {
                    continue;
                }
                let slot = triples
                    .entry(earlier.clone())
                    .or_default()
                    .entry(previous.clone())
                    .or_default()
                    .entry(following.clone())
                    .or_insert(0);
                *slot = (*slot).max(*count);
            }
        }
        *self = Self::from_counts(pairs, triples);
    }

    /// 合并另一份个人 n-gram：相同转移取次数较大的，不相加，重复合并幂等。
    pub fn merge_max(&mut self, other: &Self) {
        if other.is_empty() {
            return;
        }
        let mut pairs = self.pairs.clone();
        for (previous, next) in &other.pairs {
            let target = pairs.entry(previous.clone()).or_default();
            for (following, &count) in next {
                if count > 0 {
                    let slot = target.entry(following.clone()).or_insert(0);
                    *slot = (*slot).max(count);
                }
            }
        }
        let mut triples = self.triples.clone();
        for (earlier, by_previous) in &other.triples {
            let target_earlier = triples.entry(earlier.clone()).or_default();
            for (previous, next) in by_previous {
                let target_prev = target_earlier.entry(previous.clone()).or_default();
                for (following, &count) in next {
                    if count > 0 {
                        let slot = target_prev.entry(following.clone()).or_insert(0);
                        *slot = (*slot).max(count);
                    }
                }
            }
        }
        *self = Self::from_counts(pairs, triples);
    }

    /// 与另一份落盘数据按上次同步时的次数（键是指纹）做多进程同步：对方删掉的移除，新增或改过次数的合并进内存。
    pub fn sync_external(
        &mut self,
        external: &Self,
        synced_pairs: &HashMap<u64, u32>,
        synced_triples: &HashMap<u64, u32>,
        hash_pair: impl Fn(&str, &str) -> u64,
        hash_triple: impl Fn(&str, &str, &str) -> u64,
    ) -> bool {
        let mut changed = false;
        let mut pairs = self.pairs.clone();
        pairs.retain(|prev, next| {
            next.retain(|word, _| {
                let fp = hash_pair(prev, word);
                let keep = !synced_pairs.contains_key(&fp) || external.pair_raw(prev, word) > 0;
                if !keep {
                    changed = true;
                }
                keep
            });
            !next.is_empty()
        });
        for (prev, next) in &external.pairs {
            for (word, &count) in next {
                let fp = hash_pair(prev, word);
                let target = pairs.entry(prev.clone()).or_default();
                match target.get_mut(word) {
                    Some(ours) => {
                        let merged =
                            merge_synced_count(*ours, count, synced_pairs.get(&fp).copied());
                        if merged != *ours {
                            *ours = merged;
                            changed = true;
                        }
                    }
                    None if !synced_pairs.contains_key(&fp) => {
                        target.insert(word.clone(), count);
                        changed = true;
                    }
                    None => {}
                }
            }
        }

        let mut triples = self.triples.clone();
        triples.retain(|earlier, by_prev| {
            by_prev.retain(|prev, next| {
                next.retain(|word, _| {
                    let fp = hash_triple(earlier, prev, word);
                    let keep = !synced_triples.contains_key(&fp)
                        || external.triple_raw(earlier, prev, word) > 0;
                    if !keep {
                        changed = true;
                    }
                    keep
                });
                !next.is_empty()
            });
            !by_prev.is_empty()
        });
        for (earlier, by_prev) in &external.triples {
            for (prev, next) in by_prev {
                for (word, &count) in next {
                    let fp = hash_triple(earlier, prev, word);
                    let target = triples
                        .entry(earlier.clone())
                        .or_default()
                        .entry(prev.clone())
                        .or_default();
                    match target.get_mut(word) {
                        Some(ours) => {
                            let merged =
                                merge_synced_count(*ours, count, synced_triples.get(&fp).copied());
                            if merged != *ours {
                                *ours = merged;
                                changed = true;
                            }
                        }
                        None if !synced_triples.contains_key(&fp) => {
                            target.insert(word.clone(), count);
                            changed = true;
                        }
                        None => {}
                    }
                }
            }
        }
        if changed {
            *self = Self::from_counts(pairs, triples);
        }
        changed
    }

    /// 收集当前全部二元与三元键的指纹与次数，供多进程同步记录基线。
    pub fn fingerprints(
        &self,
        hash_pair: impl Fn(&str, &str) -> u64,
        hash_triple: impl Fn(&str, &str, &str) -> u64,
    ) -> (HashMap<u64, u32>, HashMap<u64, u32>) {
        let mut pair_fps = HashMap::new();
        for (prev, next) in &self.pairs {
            for (word, &count) in next {
                pair_fps.insert(hash_pair(prev, word), count);
            }
        }
        let mut triple_fps = HashMap::new();
        for (earlier, by_prev) in &self.triples {
            for (prev, next) in by_prev {
                for (word, &count) in next {
                    triple_fps.insert(hash_triple(earlier, prev, word), count);
                }
            }
        }
        (pair_fps, triple_fps)
    }

    fn pair_raw(&self, previous: &str, word: &str) -> u32 {
        self.pairs
            .get(previous)
            .and_then(|next| next.get(word))
            .copied()
            .unwrap_or(0)
    }

    fn triple_raw(&self, earlier: &str, previous: &str, word: &str) -> u32 {
        self.triples
            .get(earlier)
            .and_then(|by_prev| by_prev.get(previous))
            .and_then(|next| next.get(word))
            .copied()
            .unwrap_or(0)
    }

    /// 合并 `other`（[`Self::merge_max`]）会让哪些转移多出几次，供撤销时退回。
    pub fn gains_from(&self, other: &Self) -> WordTransitions {
        let mut gains = WordTransitions::default();
        for (previous, next) in &other.pairs {
            for (word, &count) in next {
                let more = count.saturating_sub(self.pair_raw(previous, word));
                if more > 0 {
                    gains.pairs.push((previous.clone(), word.clone(), more));
                }
            }
        }
        for (earlier, by_previous) in &other.triples {
            for (previous, next) in by_previous {
                for (word, &count) in next {
                    let more = count.saturating_sub(self.triple_raw(earlier, previous, word));
                    if more > 0 {
                        gains
                            .triples
                            .push((earlier.clone(), previous.clone(), word.clone(), more));
                    }
                }
            }
        }
        gains
    }

    /// 把 [`Self::gains_from`] 算出的次数退回去，退到零的删掉。
    pub fn take_back(&mut self, gains: &WordTransitions) {
        let mut pairs = std::mem::take(&mut self.pairs);
        for (previous, word, more) in &gains.pairs {
            if let Some(count) = pairs.get_mut(previous).and_then(|next| next.get_mut(word)) {
                *count = count.saturating_sub(*more);
            }
        }
        pairs.retain(|_, next| {
            next.retain(|_, count| *count > 0);
            !next.is_empty()
        });
        let mut triples = std::mem::take(&mut self.triples);
        for (earlier, previous, word, more) in &gains.triples {
            if let Some(count) = triples
                .get_mut(earlier)
                .and_then(|by_previous| by_previous.get_mut(previous))
                .and_then(|next| next.get_mut(word))
            {
                *count = count.saturating_sub(*more);
            }
        }
        triples.retain(|_, by_previous| {
            by_previous.retain(|_, next| {
                next.retain(|_, count| *count > 0);
                !next.is_empty()
            });
            !by_previous.is_empty()
        });
        *self = Self::from_counts(pairs, triples);
    }
}

#[cfg(test)]
mod tests {
    use super::merge_synced_count;

    #[test]
    fn synced_counts_follow_whoever_changed_them() {
        assert_eq!(merge_synced_count(3, 5, Some(5)), 3, "对方没动，本机减过");
        assert_eq!(merge_synced_count(6, 2, Some(5)), 3, "对方减 3，本机加 1");
        assert_eq!(merge_synced_count(5, 8, Some(5)), 8, "对方加过");
        assert_eq!(merge_synced_count(1, 1, Some(9)), 1, "还在就至少 1 次");
        assert_eq!(merge_synced_count(2, 4, None), 4, "两边各自新加");
    }
}
