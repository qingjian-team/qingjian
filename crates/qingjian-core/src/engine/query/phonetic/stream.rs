//! 流式查词时把打分结果压到有界大小：只留排得进前列的条目，免得长拼音前缀下候选无界增长。

use crate::engine::MAX_CANDIDATES;
use crate::ranking::{PreselectKey, Scored};

/// 流式查词时的分批预选保留条数，与 `ranking::rank` 的预选条数（`limit * 2`）一致。
/// 每批按同一个 [`PreselectKey`] 截断，留下的总是整表预选结果的超集，最后仍由 `rank` 排序去重。
pub(super) const STREAM_KEEP: usize = MAX_CANDIDATES * 2;
/// 流式查词缓冲超过此阈值即原地按 `PreselectKey` 压回 [`STREAM_KEEP`]，避免单字母大前缀分配数 MB 临时大堆。
pub(super) const STREAM_COMPACT_AT: usize = 4096;

/// 流式查词分批原地预选：保住需要豁免的条目（用户选过词、首音节单字），其余预计算 [`Scored::preselect_key`] 后截回 [`STREAM_KEEP`]。
/// 复用调用方的 `scratch` 缓冲，避免高频流式压缩反复申请/释放大块临时堆导致移动端 `libmalloc` 碎片膨胀。
pub(super) fn compact_stream_scored<'a>(
    scored: &mut Vec<Scored<'a>>,
    scratch: &mut Vec<(PreselectKey, Scored<'a>)>,
    mut keep_always: impl FnMut(&Scored<'a>) -> bool,
) {
    let mut protected = 0usize;
    for i in 0..scored.len() {
        if keep_always(&scored[i]) {
            scored.swap(protected, i);
            protected += 1;
        }
    }
    if scored.len().saturating_sub(protected) > STREAM_KEEP {
        scratch.clear();
        scratch.extend(
            scored
                .drain(protected..)
                .map(|item| (item.preselect_key(), item)),
        );
        scratch.select_nth_unstable_by(STREAM_KEEP, |a, b| b.0.cmp(&a.0));
        scratch.truncate(STREAM_KEEP);
        scored.extend(scratch.drain(..).map(|(_, item)| item));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use qingjian_dictionary::Match;

    fn sample_scored(text: &'static str, frequency: u32, coverage: usize) -> Scored<'static> {
        Scored {
            hit: Match {
                text,
                pinyin: "ha",
                frequency,
                reading_total: 0,
                tones: qingjian_dictionary::Tones::default(),
                exact: true,
                secondary: false,
            },
            full_last: true,
            coverage,
            abbreviated: 0,
            weight: 0,
            penalty: 0.0,
            tone_cost: 0,
            split: false,
        }
    }

    #[test]
    fn compact_stream_stays_linear_when_protected_exceeds_threshold() {
        let mut scored = Vec::new();
        let mut scratch = Vec::new();
        let mut next_compact_at = STREAM_COMPACT_AT;
        let mut compact_calls = 0usize;

        // 受保护条目超过 STREAM_COMPACT_AT 时水位随表长上移，压缩次数保持 O(N / STREAM_COMPACT_AT)
        for i in 0..(STREAM_COMPACT_AT + 800) {
            scored.push(sample_scored("哈", i as u32, 2));
            if scored.len() >= next_compact_at {
                compact_stream_scored(&mut scored, &mut scratch, |item| item.coverage == 2);
                next_compact_at = scored.len().saturating_add(STREAM_COMPACT_AT);
                compact_calls += 1;
            }
        }
        for i in 0..(STREAM_COMPACT_AT * 2 + 300) {
            scored.push(sample_scored("哈哈", i as u32, 4));
            if scored.len() >= next_compact_at {
                compact_stream_scored(&mut scored, &mut scratch, |item| item.coverage == 2);
                next_compact_at = scored.len().saturating_add(STREAM_COMPACT_AT);
                compact_calls += 1;
            }
        }
        compact_stream_scored(&mut scored, &mut scratch, |item| item.coverage == 2);

        assert!(compact_calls <= 3, "too many compactions: {compact_calls}");
        let protected_count = scored.iter().filter(|item| item.coverage == 2).count();
        let unprotected_count = scored.iter().filter(|item| item.coverage == 4).count();
        assert_eq!(protected_count, STREAM_COMPACT_AT + 800);
        assert_eq!(unprotected_count, STREAM_KEEP);
    }
}
