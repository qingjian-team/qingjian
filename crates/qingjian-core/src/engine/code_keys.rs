//! 形码的按键规则：纯形码与混输分别启用自动上屏和顶字，空码清除只用于纯形码。
//!
//! 判断在 Core，动作分两种：顶字上屏的是壳里的高亮候选（用户可能挪过高亮），所以只告诉壳该不该顶；
//! 自动上屏发生在刚敲完一键、还没有可挪的高亮时，Core 直接按首选上屏。

use super::Engine;
use crate::candidate::CandidateKind;
use crate::code_scheme::CodeScheme;

impl Engine {
    /// 敲 `c` 之前要不要先顶字：方案开着顶字、编码已满码长且有候选、`c` 是字母。
    /// 是的话壳先把高亮候选上屏，再把 `c` 收进缓冲区，它就是下一段编码的第一个字母。
    pub fn code_tops(&self, c: char) -> bool {
        let Some(scheme) = self.code.as_ref() else {
            return false;
        };
        let scope = self.composition.scope();
        let enabled = if self.phonetic {
            scheme.mixed_top
        } else {
            scheme.top
        };
        enabled
            && c.is_ascii_lowercase()
            && scope.len() >= scheme.code_length
            && self.code_input().is_some()
            && !self.code_hits(scope, 1).is_empty()
    }

    /// 方案开着自动上屏、编码刚好满码长且这个全码只有一个词时把它上屏，返回上屏的文本（与 [`Self::commit`] 一样）。
    /// 壳在每次把字母收进缓冲区之后调。同码的自定义短语排在它前面时不自动上屏，留给用户选。
    pub fn commit_unique_code(&mut self) -> Option<String> {
        let scheme = self.code.as_ref()?;
        let scope = self.composition.scope();
        let enabled = if self.phonetic {
            scheme.mixed_auto_commit
        } else {
            scheme.auto_commit
        };
        if !enabled || scope.len() != scheme.code_length {
            return None;
        }
        self.code_input()?;
        let hits = self.code_hits(scope, 2);
        if !matches!(hits.as_slice(), [only] if only.exact) {
            return None;
        }
        // 走一遍完整查询：上屏要的是出 Core 的那份候选（繁体输出开着时是繁体）
        let first = self
            .query()
            .ok()?
            .candidates
            .items
            .into_iter()
            .next()
            .filter(|candidate| candidate.kind == CandidateKind::Code)?;
        Some(self.commit(&first))
    }

    /// 是否按形码规则处理当前编码：标点先上屏高亮候选，不看 `punct_commits`。
    /// 纯形码还据此清除空码；混输须开启满码唯一上屏或形码优先续输，
    /// 且恰好满码并命中形码候选，屏蔽词过滤后也有可选项，不清除混输空码或改变短码的标点行为。
    pub fn composing_code(&self) -> bool {
        let Some(scheme) = self.code_input() else {
            return false;
        };
        if !self.phonetic {
            return true;
        }
        if !(scheme.mixed_auto_commit || scheme.mixed_top)
            || self.composition.scope().len() != scheme.code_length
            || self.code_hits(self.composition.scope(), 1).is_empty()
        {
            return false;
        }
        self.blocked.is_empty()
            || !self.scope_phrases().is_empty()
            || self.query_inner().is_ok_and(|query| {
                query.candidates.items.iter().any(|candidate| {
                    !self
                        .blocked
                        .iter()
                        .any(|word| candidate.text.contains(word.as_str()))
                })
            })
    }

    /// 这些规则生效的前提：不在英文 / 辅码态、
    /// 光标在末尾、缓冲区全是字母（问字的 `?`、直输段的 `-` 都不算编码）。
    fn code_input(&self) -> Option<&CodeScheme> {
        let scheme = self.code.as_ref()?;
        let text = self.composition.text();
        let plain = !self.english_mode
            && self.aux_code.is_none()
            && self.composition.cursor() == text.len()
            && !text.is_empty()
            && text.chars().all(|c| c.is_ascii_lowercase());
        plain.then_some(scheme)
    }
}
