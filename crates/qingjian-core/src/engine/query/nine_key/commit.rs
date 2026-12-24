//! 九宫格上屏：选候选时消耗多少缓冲区，回车时上屏什么。

use super::display;
use crate::candidate::Candidate;
use crate::engine::Engine;
use crate::nine_key;

impl Engine {
    /// 候选按音节消耗九宫格缓冲区：开模糊音时音节长度可能与输入键数不同（如 `z=zh` 下 `94` 对 `zhi`），
    /// 沿音节 DAG 对齐拿到精确消耗字节数；否则按音节长度消耗、跳过 `'`，不超过作用域；
    /// 末尾没打完的音节（候选音节比剩下的输入长）把输入吃完。
    /// 容错给出的整句对应整段输入，音节与敲错的数字对不齐，整段吃完。
    pub(in crate::engine) fn nine_key_consumed(&self, candidate: &Candidate) -> usize {
        let scope_str = self.composition.scope();
        if self.fuzzy.any() && !candidate.syllables.is_empty() {
            let (lattice, _) = nine_key::lattice_with_table(scope_str, self.nine_key_table());
            if self.is_nine_key_correction(scope_str, &lattice, candidate) {
                return scope_str.len();
            }
            if let Some(consumed) =
                display::align_consumed(&lattice, &candidate.syllables, &self.fuzzy)
            {
                return consumed.min(scope_str.len());
            }
        }
        let scope = scope_str.as_bytes();
        let mut consumed = 0;
        for syllable in &candidate.syllables {
            if consumed > 0 && scope.get(consumed) == Some(&b'\'') {
                consumed += 1;
            }
            if consumed >= scope.len() {
                break;
            }
            let span = scope[consumed..]
                .iter()
                .take(syllable.len())
                .take_while(|byte| **byte != b'\'')
                .count();
            consumed += span;
        }
        if scope.get(consumed) == Some(&b'\'') {
            consumed += 1;
        }
        consumed.min(scope.len())
    }

    /// 回车原样上屏时给的字母：拼音行上读出的拼音去掉 `'`（`64426` → `nihao`，十四键 `BUGAO` 同样），
    /// 数字与十四键的码本身对用户没有意义；切不动的尾巴原样跟在后面。
    pub(in crate::engine) fn nine_key_raw(&self) -> String {
        let Ok(query) = self.query() else {
            return self.raw_preedit().text;
        };
        let marked = query.marked_text();
        marked
            .strip_prefix(query.held.as_str())
            .unwrap_or(&marked)
            .replace('\'', "")
    }
}
