//! 全拼相邻换位纠错提示：常规候选与纠错都没有结果时，从扩展词库确认唯一可上屏的词。

use std::collections::HashSet;

use super::{Engine, Query};
use crate::correction;
use crate::parser::{self, Segmentation};

/// 一次只靠相邻两字母换位才能得到的扩展词库词条。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransposeMatch {
    /// 要上屏的词。
    pub text: String,
    /// 词典精确键里的读音音节，交给正常中文候选上屏流程。
    pub syllables: Vec<String>,
}

impl Engine {
    /// 当前查询的相邻换位提示：只认全拼，且常规整段纠错和候选都为空。
    ///
    /// 扩展词库的词必须与换位后整串拼音的完整切分逐音节精确相等；只改一处相邻字母，
    /// 被改的两个字母仍在同一音节或紧邻的两个音节里。跨词典按词面去重，两个不同的词同时吻合就
    /// 认为意图不确定，不给提示。屏蔽词与通讯录私密名也绝不提示。
    ///
    /// 接受的词应作为 [`crate::CandidateKind::Chinese`] 候选交给 [`Self::commit`]；
    /// 是否启用该功能、按哪个键上屏属于平台层。
    pub fn transpose_hint(&self, query: &Query) -> Option<TransposeMatch> {
        if !self.spelling_correction
            || self.private
            || self.extra_dictionaries.is_empty()
            || self.english_mode
            || self.shuangpin.is_some()
            || self.zhuyin
            || self.nine_key
            || self.stroke
            || self.code.is_some()
            || self.aux_code.is_some()
            || self.composition.single_chars()
            || query.correction.is_some()
            || !query.candidates.items.is_empty()
            || query.aux.is_some()
            || !query.held.is_empty()
            || !query.rest.is_empty()
            || self.composition.cursor() != self.composition.text().len()
        {
            return None;
        }
        let typed = self.composition.text();
        if self.composition.scope() != typed || !correction::eligible(typed) {
            return None;
        }
        let bytes = typed.as_bytes();
        let mut found: Option<TransposeMatch> = None;
        let mut texts = HashSet::new();
        for index in 0..bytes.len().saturating_sub(1) {
            if bytes[index] == bytes[index + 1] {
                continue;
            }
            let mut swapped = bytes.to_vec();
            swapped.swap(index, index + 1);
            let Ok(corrected) = String::from_utf8(swapped) else {
                continue;
            };
            if !parser::is_fully_segmentable(&corrected) {
                continue;
            }
            let Ok(segmentations) = parser::segment(&corrected) else {
                continue;
            };
            for segmentation in segmentations.iter().filter(|seg| {
                seg.incomplete_count() == 0
                    && seg.letters() == corrected.len()
                    && sep_is_local(seg, index)
            }) {
                let patterns = segmentation.patterns();
                for dictionary in &self.extra_dictionaries {
                    for hit in dictionary.lookup_exact(&patterns) {
                        // 屏蔽词与私密名也参与唯一性判断：它和另一个词同时吻合时意图同样不确定。
                        texts.insert(hit.text.to_owned());
                        if texts.len() > 1 {
                            return None;
                        }
                        if self.is_blocked(hit.text) || self.is_private_name(hit.text) {
                            continue;
                        }
                        if found.is_none() {
                            found = Some(TransposeMatch {
                                text: hit.text.to_owned(),
                                syllables: hit.syllables().map(str::to_owned).collect(),
                            });
                        }
                    }
                }
            }
        }
        found
    }
}

/// 被换位的两个相邻字母在纠正后的完整切分里属于同一音节或紧邻音节。
fn sep_is_local(segmentation: &Segmentation, index: usize) -> bool {
    let mut start = 0;
    let mut first = None;
    for (syllable, part) in segmentation.syllables.iter().enumerate() {
        let end = start + part.text.len();
        if (start..end).contains(&index) {
            first = Some(syllable);
        }
        if (start..end).contains(&(index + 1)) {
            return first.is_some_and(|left| syllable <= left + 1);
        }
        start = end;
    }
    false
}
