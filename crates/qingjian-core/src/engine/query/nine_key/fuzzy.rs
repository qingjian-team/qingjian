//! 九宫格 / 十四键模糊音扩展：把字节偏移 DAG 上单条边的多种键码读法按 [`FuzzyRules`] 展开，
//! 满足词库多写法查询的「互不覆盖」契约，并按位置计算原样 / 模糊扣分（[`FUZZY_PENALTY`]）。

use qingjian_dictionary::{SyllablePattern, canonical_syllable};

use crate::fuzzy::FuzzyRules;
use crate::nine_key::Position;
use crate::parser;
use crate::ranking::FUZZY_PENALTY;

/// 拥有的 `(写法, 是否完整音节)` 模式列表。
pub(super) type PatternList = Vec<(String, bool)>;

/// 词级查词（`walk_word_lattice`）单步展开后的模式与扣分信息。
pub(super) struct WordStep {
    /// 送进词库多写法查询的去重、互不覆盖模式（`text`, `complete`）。
    pub(super) patterns: Vec<(String, bool)>,

    /// 未经模糊音改写的原始模式，用于判定词库命中是否走了模糊变体。
    exact_base: Vec<(String, bool)>,

    /// 末尾完整音节集合（仅末位且 `position.complete` 时填充；只收标准音节，不含虚拟音节）。
    complete_alts: Vec<String>,

    /// 末尾完整音节经模糊音展开的全部读音（仅末位且 `position.complete` 时填充，已归一化）。
    fuzzy_readings: Vec<String>,
}

impl WordStep {
    /// 把当前步的模式借出成词库查询用的 [`SyllablePattern`]。
    pub(super) fn syllable_patterns(&self) -> Vec<SyllablePattern<'_>> {
        self.patterns
            .iter()
            .map(|(text, complete)| SyllablePattern {
                text,
                complete: *complete,
            })
            .collect()
    }

    /// 中间位置命中 `syllable` 的模糊代价：对得上原始模式为 0，否则扣 [`FUZZY_PENALTY`]。
    pub(super) fn cost(&self, syllable: &str) -> f64 {
        if self.exact_accepts(syllable) {
            0.0
        } else {
            FUZZY_PENALTY
        }
    }

    /// 末尾位置命中 `syllable` 时的 `(full_last, penalty)`：
    /// - 命中输入的完整标准音节：`full_last = true, penalty = 0.0`；
    /// - 命中完整音节（含虚拟音节如 `zuang`）的模糊读音：`full_last = true, penalty = FUZZY_PENALTY`；
    /// - 普通前缀补全：`full_last = false, penalty = 0.0`；
    /// - 模糊前缀补全：`full_last = false, penalty = FUZZY_PENALTY`。
    pub(super) fn last_outcome(
        &self,
        position_complete: bool,
        syllable: Option<&str>,
    ) -> (bool, f64) {
        let Some(syllable) = syllable else {
            return (false, 0.0);
        };
        let target = canonical_syllable(syllable);
        let typed_last = position_complete
            && self
                .complete_alts
                .iter()
                .any(|alt| canonical_syllable(alt) == target);
        if typed_last {
            return (true, 0.0);
        }
        let fuzzy_last =
            position_complete && self.fuzzy_readings.iter().any(|reading| reading == target);
        if fuzzy_last {
            return (true, FUZZY_PENALTY);
        }
        (false, self.cost(syllable))
    }

    fn exact_accepts(&self, syllable: &str) -> bool {
        self.exact_base.iter().any(|(text, complete)| {
            SyllablePattern {
                text,
                complete: *complete,
            }
            .accepts(syllable)
        })
    }
}

/// 词级查词单步的模糊音展开。
pub(super) fn expand_word_position(
    fuzzy: &FuzzyRules,
    position: &Position,
    complete_span: &[String],
    is_last: bool,
) -> WordStep {
    let base_complete = if is_last { false } else { position.complete };
    let exact_base: Vec<(String, bool)> = position
        .alternatives
        .iter()
        .map(|text| (text.clone(), base_complete))
        .collect();
    let mut patterns: Vec<(String, bool)> = Vec::new();
    for (text, complete) in &exact_base {
        let pattern = SyllablePattern {
            text,
            complete: *complete,
        };
        for form in fuzzy.alternatives(pattern) {
            patterns.push((form, *complete));
        }
    }
    let mut complete_alts = Vec::new();
    let mut fuzzy_readings = Vec::new();
    if is_last && position.complete {
        for alt in complete_span {
            if parser::is_syllable(alt) {
                complete_alts.push(alt.clone());
            }
            for reading in fuzzy.readings(alt) {
                if parser::is_syllable(&reading) {
                    let canon = canonical_syllable(&reading).to_owned();
                    if !fuzzy_readings.contains(&canon) {
                        fuzzy_readings.push(canon);
                    }
                    patterns.push((reading, true));
                }
            }
        }
    }
    dedup_patterns(&mut patterns);
    WordStep {
        patterns,
        exact_base,
        complete_alts,
        fuzzy_readings,
    }
}

/// 整句词图（`convert_nine_key`）单条边的模糊音拆分：
/// 返回 `(原样模式, 模糊新增模式)`，分别挂成代价 0 与代价 [`FUZZY_PENALTY`] 的平行边。
/// 两侧各自满足词库多写法查询的互不覆盖契约；不在标准音节表里的虚拟音节（如 `zuang`）只保留其模糊映射。
pub(super) fn split_lattice_edge(
    fuzzy: &FuzzyRules,
    base: &[SyllablePattern<'_>],
) -> (PatternList, PatternList) {
    let mut exact: Vec<(String, bool)> = Vec::new();
    let mut fuzzy_only: Vec<(String, bool)> = Vec::new();
    for pattern in base {
        if !pattern.complete || parser::is_syllable(pattern.text) {
            exact.push((pattern.text.to_owned(), pattern.complete));
        }
        for form in fuzzy.alternatives(*pattern) {
            if pattern.complete && !parser::is_syllable(&form) {
                continue;
            }
            let candidate = (form, pattern.complete);
            if !exact.iter().any(|known| covers(known, &candidate)) {
                fuzzy_only.push(candidate);
            }
        }
    }
    dedup_patterns(&mut exact);
    dedup_patterns(&mut fuzzy_only);
    (exact, fuzzy_only)
}

/// 去掉完全重复与被同列表里更宽前缀覆盖的模式，满足 `Dictionary::lookup_pattern_alt` 契约。
fn dedup_patterns(patterns: &mut Vec<(String, bool)>) {
    let mut unique: Vec<(String, bool)> = Vec::with_capacity(patterns.len());
    for item in patterns.drain(..) {
        let canon = canonical_syllable(&item.0);
        if !unique
            .iter()
            .any(|known| known.1 == item.1 && canonical_syllable(&known.0) == canon)
        {
            unique.push(item);
        }
    }
    let snapshot = unique.clone();
    unique.retain(|item| {
        !snapshot.iter().any(|other| {
            !(other.1 == item.1 && canonical_syllable(&other.0) == canonical_syllable(&item.0))
                && covers(other, item)
        })
    });
    *patterns = unique;
}

/// 模式 `a` 是否完全覆盖模式 `b`（`b` 能命中的任何词 `a` 也都能命中）。
fn covers(a: &(String, bool), b: &(String, bool)) -> bool {
    let a_canon = canonical_syllable(&a.0);
    let b_canon = canonical_syllable(&b.0);
    if !a.1 {
        b_canon.starts_with(a_canon)
    } else {
        b.1 && a_canon == b_canon
    }
}
