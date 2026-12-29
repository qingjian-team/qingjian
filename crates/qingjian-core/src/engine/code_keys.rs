//! 形码的按键规则：纯形码与混输分别启用自动上屏和顶字，标点与空码只用于纯形码。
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

    /// 满码空码（敲错全码、码表无候选）后再敲字母：纯形码且开启 `clear_on_empty` 时先清空错码再收进这个字母重起，
    /// 不必连按退格（#1001）。混输与 `z` 临时拼音不触发。
    pub fn code_clears_empty(&self, c: char) -> bool {
        let Some(scheme) = self.code_input() else {
            return false;
        };
        if self.phonetic || !scheme.clear_on_empty || !c.is_ascii_lowercase() {
            return false;
        }
        let scope = self.composition.scope();
        scope.len() >= scheme.code_length && self.code_hits(scope, 1).is_empty()
    }

    /// 候选窗要不要把 [`crate::Candidate::aux_code`] 画出来。
    ///
    /// - 引导键辅码态里只看 `[general] aux_code_show`（关着时筛码仍不把辅码画到候选旁）；
    /// - 其余状态里，开了 `[general] aux_code_show`、当前形码方案开了 `[code.<id>] show_code`，
    ///   或纯 86 五笔正在用 `z` 临时拼音反查，都显示。
    pub fn shows_candidate_code(&self) -> bool {
        if self.in_aux() {
            return self.aux_show;
        }
        self.aux_show
            || self.code.as_ref().is_some_and(|scheme| scheme.show_code)
            || self.wubi_temp_pinyin(self.composition.scope()).is_some()
    }

    /// 纯 86 五笔下以 `z` 引出的临时拼音反查（`zhao` → 查拼音 `hao` 并标注五笔编码，#355）。
    /// 86 五笔码表不含 `z` 开头的编码，仅在纯形码且 `z` 后还有拼音字母时启用。
    pub(in crate::engine) fn wubi_temp_pinyin<'a>(&self, keys: &'a str) -> Option<&'a str> {
        let scheme = self.code.as_ref()?;
        if self.phonetic || !scheme.wubi_phrases || self.english_mode || self.aux_code.is_some() {
            return None;
        }
        let body = keys.strip_prefix('z')?;
        (!body.is_empty() && body.bytes().all(|b| b.is_ascii_lowercase() || b == b'\''))
            .then_some(body)
    }

    /// 只用形码、缓冲区里是一段编码。壳据此按五笔的习惯处理两件事：
    /// 会转全角的标点总是先把高亮候选上屏再补标点（不看 `[general] punct_commits`），
    /// 编码查不到词（空码）时空格与标点把编码清掉，不把字母原样打进正文。
    pub fn composing_code(&self) -> bool {
        !self.phonetic && self.code_input().is_some()
    }

    /// 这些规则生效的前提：不在英文 / 辅码态、非 `z` 临时拼音、
    /// 光标在末尾、缓冲区全是字母（问字的 `?`、直输段的 `-` 都不算编码）。
    fn code_input(&self) -> Option<&CodeScheme> {
        let scheme = self.code.as_ref()?;
        let text = self.composition.text();
        let plain = !self.english_mode
            && self.aux_code.is_none()
            && self.composition.cursor() == text.len()
            && !text.is_empty()
            && text.chars().all(|c| c.is_ascii_lowercase())
            && self.wubi_temp_pinyin(text).is_none();
        plain.then_some(scheme)
    }
}
