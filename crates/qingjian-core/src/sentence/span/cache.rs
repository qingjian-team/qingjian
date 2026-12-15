use std::collections::HashMap;
use std::sync::Arc;

use qingjian_dictionary::{SyllablePattern, canonical_syllable};

use super::word::SpanWord;

/// 缓存最多存多少个格子，超过就整个清掉（一次整句最多几百个格子，正常输入远到不了）。
pub const MAX_SPAN_CACHE_ENTRIES: usize = 8192;

/// 词图格子候选的缓存：键是格子的模式（各位置的写法与是否完整），值是排好、截好的候选。
///
/// 敲键是增量的：第 n+1 键只新增以它结尾的几个格子，其余格子上一键都算过，而格子查词是整句转换里最贵的一步
/// （每个简拼位置都要在词库里逐音节块收窄）。候选与词库、用户词、用户选择次数、个人出现次数有关，
/// 这些一变（上屏 / 学习）就整个清掉，由 Engine 负责。
/// 搜索规模（[`SearchLimits`](crate::sentence::SearchLimits)）也决定候选留几条，一变同样整个清掉。
#[derive(Debug, Default)]
pub struct SpanCache {
    /// 格子模式 → (候选, 是否存在以该串为前缀的更长词)。
    entries: HashMap<String, (Arc<[SpanWord]>, Option<bool>)>,
    /// 复用查询键缓冲：缓存命中时零堆分配。
    key_buf: String,
}

impl SpanCache {
    /// 把格子模式写入复用缓冲（不清空，由调用方负责清空）。
    fn write_key(key: &mut String, span: &[Vec<SyllablePattern<'_>>]) {
        for (index, position) in span.iter().enumerate() {
            if index > 0 {
                key.push(' ');
            }
            for (alt, pattern) in position.iter().enumerate() {
                if alt > 0 {
                    key.push('|');
                }
                key.push_str(canonical_syllable(pattern.text));
                if !pattern.complete {
                    key.push('…');
                }
            }
        }
    }

    /// 把带声调的格子模式写入复用缓冲。
    fn write_toned_key(key: &mut String, span: &[Vec<SyllablePattern<'_>>], tones: &[Option<u8>]) {
        Self::write_key(key, span);
        if tones.iter().any(Option::is_some) {
            key.push('#');
            for (index, tone) in tones.iter().enumerate() {
                if index > 0 {
                    key.push(' ');
                }
                key.push(char::from(b'0' + tone.unwrap_or(0)));
            }
        }
    }

    /// 格子的缓存键：每个位置的各种写法用 `|` 连、前缀写法带 `…`，位置之间空格。
    pub fn key(span: &[Vec<SyllablePattern<'_>>]) -> String {
        let mut key = String::with_capacity(span.len() * 8);
        Self::write_key(&mut key, span);
        key
    }

    /// 同 [`Self::key`]，注音敲了声调时把各位置的声调接在后面（`ma ma#1 5`，没敲的记 0）：
    /// 格子候选按声调打折，同一串音节换了声调要另算。
    pub fn toned_key(span: &[Vec<SyllablePattern<'_>>], tones: &[Option<u8>]) -> String {
        let mut key = String::with_capacity(span.len() * 8 + tones.len() * 2 + 1);
        Self::write_toned_key(&mut key, span, tones);
        key
    }

    /// 同 [`Self::key`]，双拼直接辅码带逐字辅码约束时把各位置的辅码前缀接在后面（`ni hao@r -`）：
    /// 全空时与 [`Self::key`] 相同，与普通词图共享缓存。
    pub fn aux_key(span: &[Vec<SyllablePattern<'_>>], aux: &[Option<&str>]) -> String {
        let mut key = Self::key(span);
        if aux.iter().any(Option::is_some) {
            key.push('@');
            for (index, code) in aux.iter().enumerate() {
                if index > 0 {
                    key.push(' ');
                }
                key.push_str(code.unwrap_or("-"));
            }
        }
        key
    }

    /// 有就直接给，没有就算一次存起来。
    pub fn get_or_insert_with(
        &mut self,
        key: String,
        compute: impl FnOnce() -> Vec<SpanWord>,
    ) -> Arc<[SpanWord]> {
        if let Some((found, _)) = self.entries.get(&key) {
            return Arc::clone(found);
        }
        if self.entries.len() >= MAX_SPAN_CACHE_ENTRIES {
            self.entries.clear();
        }
        let words: Arc<[SpanWord]> = compute().into();
        self.entries.insert(key, (Arc::clone(&words), None));
        words
    }

    /// 同 [`Self::get_or_insert_with`]，同时缓存「词库里是否还有以这串位置为前缀的更长词」给词图剪枝。
    pub fn get_or_insert_step(
        &mut self,
        key: String,
        compute: impl FnOnce() -> (Vec<SpanWord>, bool),
    ) -> (Arc<[SpanWord]>, bool) {
        if let Some((found, Some(has_longer))) = self.entries.get(&key) {
            return (Arc::clone(found), *has_longer);
        }
        if self.entries.len() >= MAX_SPAN_CACHE_ENTRIES {
            self.entries.clear();
        }
        let (words, has_longer) = compute();
        let words: Arc<[SpanWord]> = words.into();
        self.entries
            .insert(key, (Arc::clone(&words), Some(has_longer)));
        (words, has_longer)
    }

    /// 同 [`Self::get_or_insert_step`]，直接按格子模式与声调查缓存：命中时复用内部缓冲、零堆分配。
    pub fn get_or_insert_step_toned(
        &mut self,
        span: &[Vec<SyllablePattern<'_>>],
        tones: &[Option<u8>],
        compute: impl FnOnce() -> (Vec<SpanWord>, bool),
    ) -> (Arc<[SpanWord]>, bool) {
        self.key_buf.clear();
        Self::write_toned_key(&mut self.key_buf, span, tones);
        if let Some((found, Some(has_longer))) = self.entries.get(self.key_buf.as_str()) {
            return (Arc::clone(found), *has_longer);
        }
        if self.entries.len() >= MAX_SPAN_CACHE_ENTRIES {
            self.entries.clear();
        }
        let (words, has_longer) = compute();
        let words: Arc<[SpanWord]> = words.into();
        self.entries
            .insert(self.key_buf.clone(), (Arc::clone(&words), Some(has_longer)));
        (words, has_longer)
    }

    /// 词库、用户词或学习数据变了：全部作废。
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_distinguishes_completeness_and_alternatives() {
        let full = vec![vec![SyllablePattern::complete("kai")]];
        let prefix = vec![vec![SyllablePattern::prefix("kai")]];
        let fuzzy = vec![vec![
            SyllablePattern::prefix("z"),
            SyllablePattern::prefix("zh"),
        ]];
        assert_eq!(SpanCache::key(&full), "kai");
        assert_eq!(SpanCache::key(&prefix), "kai…");
        assert_eq!(SpanCache::key(&fuzzy), "z…|zh…");
        assert_ne!(SpanCache::key(&full), SpanCache::key(&prefix));
        assert_eq!(SpanCache::toned_key(&full, &[]), "kai");
        assert_eq!(SpanCache::toned_key(&full, &[None]), "kai");
        assert_eq!(SpanCache::toned_key(&full, &[Some(3)]), "kai#3");
        assert_eq!(SpanCache::aux_key(&full, &[None]), "kai");
        assert_eq!(SpanCache::aux_key(&full, &[Some("r")]), "kai@r");
        assert_ne!(
            SpanCache::aux_key(&full, &[None]),
            SpanCache::aux_key(&full, &[Some("r")])
        );
    }

    #[test]
    fn second_lookup_is_served_from_the_cache() {
        let mut cache = SpanCache::default();
        let mut computed = 0;
        let mut fetch = |cache: &mut SpanCache| {
            cache.get_or_insert_with("kai fa".to_owned(), || {
                computed += 1;
                vec![SpanWord {
                    text: "开发".to_owned(),
                    syllables: vec!["kai".to_owned(), "fa".to_owned()],
                    frequency: 9,
                    secondary: false,
                    penalty: 0.0,
                    tone: 0.0,
                    reading: 0.0,
                }]
            })
        };
        let first = fetch(&mut cache);
        let second = fetch(&mut cache);
        assert_eq!(first, second);
        assert_eq!(computed, 1);
        assert_eq!(cache.len(), 1);
        cache.clear();
        assert!(cache.is_empty());
    }
}
