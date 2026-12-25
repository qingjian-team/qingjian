//! 九宫格容错，只在两种情况下补一条纠正后的整句：
//! - 数字串按原样走不通（切出尾巴、没有完整路径，或末音节残缺又没有盖住整段的词）：试压边键、相邻换位与断点附近的邻键；
//! - 原样走得通、但有键压在边上：只试最压边的那一个，纠正后要明显更通顺才给。
//!
//! 每个数字键本来就有三四个字母，逐位展开邻键会淹没正常候选，所以不进整句词图。

use crate::candidate::{Candidate, CandidateKind};
use crate::engine::Engine;
use crate::nine_key::{self, Keypad, Lattice, adjacent_digits};
use crate::sentence::Conversion;

/// 走不通时相邻两位换位的代价（nat）。
const TRANSPOSE_COST: f64 = 3.5;

/// 走不通时换成邻键的代价（nat）：没有落点依据，比换位和压边都贵。
const SUBSTITUTE_COST: f64 = 4.5;

/// 原样走得通时，压边纠正要比原样多出的得分（nat）。
const EDGE_WIN_MARGIN: f64 = 0.5;

/// 参与容错的数字串长度。
const LENGTHS: std::ops::RangeInclusive<usize> = 3..=24;

/// 原样走得通时，短于这个长度的数字串不试压边：读法太多，比分靠不住。
const MIN_EDGE_LEN: usize = 4;

/// 断点往前、往后各看几位的邻键：敲错的键多在切不动的地方附近。
const BREAK_BEFORE: usize = 2;
const BREAK_AFTER: usize = 1;

impl Engine {
    /// 纠正后的整句，该放首位；不需要纠或没有更好的读法时为空。
    /// `first_covers_all` 是词级候选的第一个有没有按完整音节盖住整段。
    pub(super) fn nine_key_typo_candidate(
        &self,
        keys: &str,
        lattice: &Lattice,
        first_covers_all: bool,
        items: &[Candidate],
    ) -> Option<Candidate> {
        if !self.nine_key_typo_applies(keys) {
            return None;
        }
        let readable = lattice.end() == keys.len() && lattice.has_complete_path();
        let found = if readable && (lattice.has_full_complete_path() || first_covers_all) {
            self.nine_key_edge_correction(keys, lattice)?
        } else {
            let (score, found) = self
                .nine_key_variants(keys, lattice)
                .into_iter()
                .filter_map(|(variant, cost)| {
                    let conversion = self.convert_corrected(&variant)?;
                    Some((conversion.score - cost, conversion))
                })
                .reduce(|best, next| if next.0 > best.0 { next } else { best })?;
            // 只是末音节还没打完的，原样通顺就不抢：用户多半正打到一半
            if readable
                && self
                    .convert_nine_key(keys, lattice)
                    .is_some_and(|typed| !typed.has_placeholder() && score <= typed.score)
            {
                return None;
            }
            found
        };
        if items
            .iter()
            .any(|c| c.text == found.text && c.syllables == found.syllables)
        {
            return None;
        }
        Some(Candidate {
            text: found.text,
            kind: CandidateKind::Sentence,
            syllables: found.syllables,
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        })
    }

    /// `candidate` 是容错给出的整句时，它对应的整句转换（上屏时按词学习用）。
    pub(super) fn nine_key_corrected_conversion(
        &self,
        keys: &str,
        lattice: &Lattice,
        candidate: &Candidate,
    ) -> Option<Conversion> {
        if !self.nine_key_typo_applies(keys) {
            return None;
        }
        self.nine_key_variants(keys, lattice)
            .into_iter()
            .filter_map(|(variant, _)| self.convert_corrected(&variant))
            .find(|c| c.text == candidate.text && c.syllables == candidate.syllables)
    }

    /// `candidate` 是不是容错给出的整句：原样转不出它，某个纠正写法转得出。
    pub(super) fn is_nine_key_correction(
        &self,
        keys: &str,
        lattice: &Lattice,
        candidate: &Candidate,
    ) -> bool {
        candidate.kind == CandidateKind::Sentence
            && self
                .convert_nine_key(keys, lattice)
                .is_none_or(|c| c.text != candidate.text || c.syllables != candidate.syllables)
            && self
                .nine_key_corrected_conversion(keys, lattice, candidate)
                .is_some()
    }

    fn nine_key_typo_applies(&self, keys: &str) -> bool {
        self.spelling_correction
            && self.keypad == Keypad::Nine
            && LENGTHS.contains(&keys.len())
            && keys.bytes().all(|b| (b'2'..=b'9').contains(&b))
    }

    /// 原样走得通时最压边那一键的纠正，得分不明显高于原样时为空。
    fn nine_key_edge_correction(&self, keys: &str, lattice: &Lattice) -> Option<Conversion> {
        if keys.len() < MIN_EDGE_LEN {
            return None;
        }
        let (variant, cost) = self
            .nine_key_edge_variants(keys)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let found = self.convert_corrected(&variant)?;
        let typed = self.convert_nine_key(keys, lattice)?;
        (found.text != typed.text && found.score - cost > typed.score + EDGE_WIN_MARGIN)
            .then_some(found)
    }

    /// 压边的键各换成它压向的那个键，代价由落点定。
    fn nine_key_edge_variants(&self, keys: &str) -> impl Iterator<Item = (String, f64)> {
        self.composition
            .scope_touch_hints()
            .iter()
            .enumerate()
            .filter_map(move |(at, hint)| {
                let hint = (*hint)?;
                Some((replace_digit(keys, at, hint.alt)?, hint.cost))
            })
    }

    /// 走不通时要试的写法与代价：压边键、相邻换位、断点附近的邻键。同一写法只留先出现（代价低）的。
    fn nine_key_variants(&self, keys: &str, lattice: &Lattice) -> Vec<(String, f64)> {
        let mut variants: Vec<(String, f64)> = self.nine_key_edge_variants(keys).collect();
        let bytes = keys.as_bytes();
        let last = bytes.len() - 1;
        let mut push = |variant: Option<String>, cost: f64| {
            if let Some(variant) = variant
                && !variants.iter().any(|(known, _)| *known == variant)
            {
                variants.push((variant, cost));
            }
        };
        for at in (0..last).filter(|&at| bytes[at] != bytes[at + 1]) {
            let mut swapped = bytes.to_vec();
            swapped.swap(at, at + 1);
            push(String::from_utf8(swapped).ok(), TRANSPOSE_COST);
        }
        let broken = lattice.end().min(last);
        let near_break = broken.saturating_sub(BREAK_BEFORE)..=(broken + BREAK_AFTER).min(last);
        for (at, &byte) in bytes.iter().enumerate() {
            if near_break.contains(&at) {
                for &digit in adjacent_digits(char::from(byte)) {
                    push(replace_digit(keys, at, digit), SUBSTITUTE_COST);
                }
            }
        }
        variants
    }

    /// 纠正后的数字串转成整句；只走每个音节都打完的切法，不拿另一段残缺的来换。
    fn convert_corrected(&self, keys: &str) -> Option<Conversion> {
        let (lattice, tail) = nine_key::lattice_with_table(keys, self.nine_key_table());
        if !tail.is_empty() {
            return None;
        }
        self.convert_nine_key(keys, &lattice.into_complete()?)
            .filter(|c| !c.has_placeholder() && !c.words.is_empty())
    }
}

/// 把 `keys` 的第 `at` 位换成 `digit`。
fn replace_digit(keys: &str, at: usize, digit: char) -> Option<String> {
    let mut bytes = keys.as_bytes().to_vec();
    *bytes.get_mut(at)? = u8::try_from(digit).ok()?;
    String::from_utf8(bytes).ok()
}
