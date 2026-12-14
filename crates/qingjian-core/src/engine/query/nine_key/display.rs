//! 九宫格给壳显示的两样东西：拼音列与拼音行。

use std::cmp::Reverse;

use qingjian_dictionary::{SyllablePattern, canonical_syllable};

use crate::candidate::{Candidate, CandidateKind};
use crate::fuzzy::FuzzyRules;
use crate::nine_key::{CodeTable, Lattice, Position, Shape};

/// 拼音列：从第一个未选定位置起枚举全部合法完整音节、叹词读法与兜底单字母，不按最长结构切法硬钉顶部。
///
/// 排序分两档：完整音节与叹词在前，单字母在后；档内优先「在当前候选里出现最靠前的音节」，
/// 其次按词库最高字频与用户词频（`syllable_weight`），最后按长度降序与字典序。
pub(super) fn pinyin_choices(
    keys: &str,
    table: &CodeTable,
    fuzzy: &FuzzyRules,
    shape: Option<&Shape>,
    items: &[Candidate],
    syllable_weight: impl Fn(&str) -> (u32, u32),
) -> Vec<String> {
    let Some((index, position)) = shape.and_then(Shape::first_open) else {
        return Vec::new();
    };
    let mut choices = table.spellings_from(keys, position.start);
    for alternative in &position.alternatives {
        if !choices.iter().any(|known| known == alternative) {
            choices.push(alternative.clone());
        }
    }
    let has_fuzzy = fuzzy.any();
    let rank = |spelling: &str| {
        let prefix_match =
            spelling.len() == 1 || (position.prefix && spelling.len() == position.len);
        items
            .iter()
            .position(|c| {
                c.syllables.get(index).is_some_and(|syllable| {
                    if prefix_match {
                        syllable.starts_with(spelling)
                            || (has_fuzzy && fuzzy_prefix_matches(fuzzy, spelling, syllable))
                    } else {
                        syllable == spelling || (has_fuzzy && fuzzy.is_variant(spelling, syllable))
                    }
                })
            })
            .unwrap_or(usize::MAX)
    };
    choices.sort_by_cached_key(|spelling| {
        let single = usize::from(spelling.len() == 1);
        let candidate_rank = rank(spelling);
        let (user_weight, dict_freq) = syllable_weight(spelling);
        (
            single,
            candidate_rank,
            Reverse(user_weight),
            Reverse(dict_freq),
            Reverse(spelling.len()),
            spelling.clone(),
        )
    });
    choices
}

/// 拼音行：沿音节 DAG 把首选候选的音节逐段对齐回输入，保证任何 DAG 边界切法胜出时拼音行都与首选一致；
/// 候选只覆盖前面一段时剩余部分按结构最优切法补齐；对不上时回退最优结构切法。最后接切不动的尾巴。
pub(super) fn marked(
    keys: &str,
    lattice: &Lattice,
    fallback: Option<&Shape>,
    first: Option<&Candidate>,
    tail: &str,
    fuzzy: &FuzzyRules,
) -> Option<String> {
    if let Some(candidate) = first
        && candidate.kind == CandidateKind::English
        && candidate.text.len() == keys.len()
        && candidate.text.is_ascii()
    {
        return Some(candidate.text.clone());
    }
    if lattice.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    if let Some(candidate) = first.filter(|c| !c.syllables.is_empty())
        && let Some(end_offset) =
            align_candidate(lattice, 0, &candidate.syllables, fuzzy, &mut parts)
    {
        for position in lattice.suffix_positions(end_offset) {
            parts.push(&position.alternatives[0]);
        }
    } else {
        let shape = fallback?;
        for position in &shape.positions {
            parts.push(&position.alternatives[0]);
        }
    }
    if !tail.is_empty() {
        parts.push(tail);
    }
    Some(parts.join("'"))
}

/// 沿 DAG 把候选音节对齐回输入，返回消耗到的字节偏移（已跳过紧跟的 `'`），供开模糊音时精确上屏消耗用。
pub(super) fn align_consumed(
    lattice: &Lattice,
    syllables: &[String],
    fuzzy: &FuzzyRules,
) -> Option<usize> {
    if lattice.is_empty() || syllables.is_empty() {
        return None;
    }
    let mut parts = Vec::with_capacity(syllables.len());
    align_candidate(lattice, 0, syllables, fuzzy, &mut parts)
}

#[derive(Clone, Copy)]
enum MatchPass {
    Exact,
    FuzzyExact,
    Prefix,
}

/// 在 DAG 上从字节偏移 `offset` 起把 `syllables` 逐个匹配成边写法，成功返回落到的字节偏移。
fn align_candidate<'a>(
    lattice: &'a Lattice,
    offset: usize,
    syllables: &[String],
    fuzzy: &FuzzyRules,
    parts: &mut Vec<&'a str>,
) -> Option<usize> {
    let Some((syllable, rest)) = syllables.split_first() else {
        return Some(offset);
    };
    let has_fuzzy = fuzzy.any();
    // 优先完整等长匹配，再走模糊完整音节匹配（如 `94` 的 `zi` 对 `zhi`），最后退回前缀匹配
    let passes: &[MatchPass] = if has_fuzzy {
        &[MatchPass::Exact, MatchPass::FuzzyExact, MatchPass::Prefix]
    } else {
        &[MatchPass::Exact, MatchPass::Prefix]
    };
    for &pass in passes {
        // 长边在前：同一模糊音开着多条规则时（如 z=zh 与 an=ang 同开，98264 既能读 zuang 也能读 zuan+g），
        // 优先消耗整段长边，避免误切出多余尾巴。
        for edge in lattice.edges_at(offset).iter().rev() {
            let Some(written) = position_match(&edge.position, syllable, fuzzy, pass) else {
                continue;
            };
            parts.push(written);
            if let Some(end) = align_candidate(lattice, edge.next, rest, fuzzy, parts) {
                return Some(end);
            }
            parts.pop();
        }
    }
    None
}

fn position_match<'a>(
    position: &'a Position,
    syllable: &str,
    fuzzy: &FuzzyRules,
    pass: MatchPass,
) -> Option<&'a str> {
    match pass {
        MatchPass::Exact => position
            .alternatives
            .iter()
            .find(|a| canonical_syllable(a) == canonical_syllable(syllable))
            .map(String::as_str),
        MatchPass::FuzzyExact => position
            .alternatives
            .iter()
            .find(|a| fuzzy.is_variant(a, syllable))
            .map(String::as_str),
        MatchPass::Prefix => position
            .prefix
            .then(|| {
                let target = canonical_syllable(syllable);
                position
                    .alternatives
                    .iter()
                    .find(|a| target.starts_with(canonical_syllable(a)))
                    .or_else(|| {
                        fuzzy.any().then(|| {
                            position
                                .alternatives
                                .iter()
                                .find(|a| fuzzy_prefix_matches(fuzzy, a, syllable))
                        })?
                    })
            })
            .flatten()
            .map(String::as_str),
    }
}

fn fuzzy_prefix_matches(fuzzy: &FuzzyRules, written: &str, syllable: &str) -> bool {
    fuzzy
        .alternatives(SyllablePattern::prefix(written))
        .iter()
        .any(|form| SyllablePattern::prefix(form).accepts(syllable))
}
