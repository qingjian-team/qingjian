//! [`crate::Engine::annotate`] 与上屏时补查译文共用的查法。

use std::time::Instant;

use super::AnnotationReport;
use crate::candidate::{CandidateKind, CandidateList, Language, Translation};
use crate::engine::Engine;

impl Engine {
    /// 给候选补上译文与中文词条释义。与 [`Self::query`] 分开调用，平台层可以先画候选再补画译文。
    pub fn annotate(&self, list: &mut CandidateList) -> AnnotationReport {
        let start = Instant::now();
        let mut hits = 0;
        for candidate in &mut list.items {
            // 繁体输出开着时按简体原文查：释义表的键是简体
            let simplified = self.traditional.restore(&candidate.text);
            let lookup_key = simplified.as_deref().unwrap_or(&candidate.text);
            candidate.translation = self.displayed_translation(candidate.kind, lookup_key);
            // 中文词条释义独立于外语学习译文：自定义短语自带注释优先，否则查中文释义表
            if let Some(comment) = &mut candidate.comment {
                *comment = self.traditional.convert(comment);
            } else if candidate.kind != CandidateKind::English
                && !self.chinese_glossary.is_empty()
                && let Some(gloss) = self.chinese_glossary.get(lookup_key)
            {
                candidate.comment = Some(self.traditional.convert(gloss));
            }
            hits += usize::from(candidate.translation.is_some() || candidate.comment.is_some());
        }
        AnnotationReport {
            total: list.items.len(),
            hits,
            elapsed: start.elapsed(),
        }
    }

    /// 一条候选在候选窗里显示的那份译文。[`Self::annotate`] 逐条标注、[`Self::commit_recorded`]
    /// 给壳没标过译文的候选补查都走这里，两边查法与后处理完全一样。
    ///
    /// `simplified` 是候选的简体原文：释义表的键是简体，繁体输出开着时调用方先用
    /// `self.traditional.restore` 换回简体再传进来。查到的中文释义（英文候选的中文译词）
    /// 再跟着转成繁体——候选文本已经是繁体了，释义不能还是简体——并补上音标。自定义短语不标译文。
    pub(in crate::engine) fn displayed_translation(
        &self,
        kind: CandidateKind,
        simplified: &str,
    ) -> Option<Translation> {
        // 学习语言关着（NoTranslator，language == Language::Chinese）时双向都不出译文，
        // 避免把「译文」设为「不显示」后英文候选右侧仍显示中文释义。
        if self.translator.language() == Language::Chinese {
            return None;
        }
        let mut translation = match kind {
            CandidateKind::Custom(_) => None,
            // 英文候选按敲的大小写显示（Company / COMPANY），释义表键是小写
            CandidateKind::English => self.english_translator.translate(simplified).or_else(|| {
                self.english_translator
                    .translate(&simplified.to_ascii_lowercase())
            }),
            _ => self
                .translator
                .translate(simplified)
                .map(|mut translation| {
                    self.mark_fresh(&mut translation);
                    translation
                }),
        }?;
        self.traditional.apply_translation(&mut translation);
        self.annotate_pronunciation(&mut translation);
        Some(translation)
    }
}
