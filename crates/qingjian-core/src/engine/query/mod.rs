//! 候选生成：按输入模式分派查询。各模式的实现在兄弟文件里，共用的候选构造留在这里。

use std::time::Instant;

use converting::trim_sentence_alternates;

use crate::engine::Learner;
use crate::engine::keys::is_raw;
use crate::ranking::{self, Scored};
use crate::{Candidate, CandidateKind, Engine, ParseError};

mod abbreviating;
mod aux_hint;
mod code;
mod converting;
mod diagnosing;
mod direct_aux;
mod english_mix;
mod fusing;
mod generating;
mod lookup;
mod modes;
mod nine_key;
mod phonetic;
mod result;
mod snapshot;

pub(in crate::engine) use direct_aux::DirectAuxSnapshot;
pub(in crate::engine) use nine_key::KeypadWordIndex;

pub(crate) use english_mix::{EnglishHead, EnglishTail};
pub use result::Query;
pub(super) use result::{join_marked, join_spelled};
pub(super) use snapshot::QuerySnapshot;

impl Engine {
    /// 解析当前缓冲区并生成排好序的候选。**不带译文**，译文由 [`Self::annotate`] 补。
    ///
    /// 光标停在拼音中间时只按光标前的那段算候选（`ni|hao` 出 你），光标后的拼音留着，
    /// 上屏之后接着组句；见 [`crate::Composition::scope`]。
    pub fn query(&self) -> Result<Query, ParseError> {
        self.last_rescored.set(false);
        self.last_choice.set(None);
        self.last_choice_scores.borrow_mut().clear();
        self.corrected_alternates.borrow_mut().clear();
        self.direct_aux_consumptions.borrow_mut().scope.clear();
        self.direct_aux_consumptions
            .borrow_mut()
            .consumptions
            .clear();
        self.forget_stale_compose();
        let mut query = if let Some((cached, corrected)) = self.take_choice_snapshot() {
            *self.corrected_alternates.borrow_mut() = corrected;
            cached
        } else {
            let mut query = match self.query_inner() {
                Ok(query) => query,
                Err(error) => {
                    // 整段输入是符号表的键（`alpha`、`upsilon` 这些拼不出拼音的英文名）：
                    // 给一条只有该符号的候选，别让用户因为「拼不出来」就看不到它
                    if let Some(candidate) = self.typed_symbol_candidate() {
                        let mut symbol_query = Query::custom_only(
                            &self.composition.typed_text(),
                            self.composition.cursor(),
                            self.shuangpin.is_some() || self.zhuyin,
                            self.shuangpin.is_some() && self.shuangpin_raw_preedit,
                            self.shuangpin.is_some() && self.shuangpin_raw_window,
                            self.composition.scope(),
                            self.marked_rest(self.composition.rest()),
                        );
                        symbol_query.candidates.items.push(candidate);
                        symbol_query.aux = self.aux_segment();
                        symbol_query.held = self.held_text();
                        return Ok(symbol_query);
                    }
                    if !self
                        .custom_phrases
                        .iter()
                        .any(|p| p.enabled && p.code == self.composition.scope())
                    {
                        return Err(error);
                    }
                    Query::custom_only(
                        &self.composition.typed_text(),
                        self.composition.cursor(),
                        self.shuangpin.is_some() || self.zhuyin,
                        self.shuangpin.is_some() && self.shuangpin_raw_preedit,
                        self.shuangpin.is_some() && self.shuangpin_raw_window,
                        self.composition.scope(),
                        self.marked_rest(self.composition.rest()),
                    )
                }
            };
            query.aux = self.aux_segment();
            query.held = self.held_text();
            // 屏蔽词先过一遍：排在后面几步（重排、补单字、留联系人）之前，省得给不出的词排序
            if !self.blocked.is_empty() {
                query.candidates.items.retain(|item| {
                    !self
                        .blocked
                        .iter()
                        .any(|word| item.text.contains(word.as_str()))
                });
            }
            // 辅码态只出命中码的词：自定义短语没有码，不出
            if self.aux_filter().is_none() {
                self.insert_custom_phrases(&mut query.candidates.items);
            }
            self.order_by_context(&mut query.candidates.items);
            query
        };
        // 整段输入就是符号表的键（`upsilon` 拼不出拼音，但上游会把它当英文候选放过去）时补一条
        if let Some(candidate) = self.typed_symbol_candidate()
            && !query
                .candidates
                .items
                .iter()
                .any(|item| item.text == candidate.text)
        {
            query.candidates.items.push(candidate);
        }
        if let Some(pending_request) = self.rerank_choices(&mut query.candidates.items) {
            self.save_choice_snapshot(pending_request, &query);
        }
        self.lift_contact(&mut query.candidates.items);
        trim_sentence_alternates(&mut query.candidates.items);
        // 降权放在重排、提联系人与整句截断之后：挪动格数与用户看到的候选顺序一致，不会被知意拉回首位
        self.apply_demotions(&mut query.candidates.items);
        if self.composition.single_chars() {
            ranking::keep_only_single_chars(&mut query.candidates.items);
        }
        // 整句截完、重排完才数得准第一页上排了什么（截之前可能还有十几条整句）；只有拼音输入有切分。
        // 辅码筛词时顺序按码的匹配程度排过，不再挪
        let several = self.aux_filter().is_none()
            && query
                .segmentations
                .first()
                .is_some_and(|best| best.syllables.len() > 1);
        // 选过的词不挪：盖住的是输入的哪一段这里不知道，开头每一段都问一遍（只问单字前面那几个词）；
        // 双拼 / 注音的选择按解码后的全拼记，这里也查解码后的全拼。
        let letters = self.choice_input_key(self.composition.scope());
        ranking::keep_single_char_on_first_page(&mut query.candidates.items, several, |c| {
            letters
                .char_indices()
                .map(|(at, ch)| at + ch.len_utf8())
                .any(|end| self.learner.choice_weight(&letters[..end], &c.text) > 0)
                || (self.nine_key
                    && !c.syllables.is_empty()
                    && self.learner.choice_weight(&c.syllables.concat(), &c.text) > 0)
        });
        // 屏蔽词过滤、备选整句截断、单字首页保底都会抽走前排中文词，把英文块往前顺移；
        // 最后再兜底对齐一次 `[general] english_min_position`，避免设定第 7 位却滑到第 6 位。
        self.place_english(&mut query.candidates.items);
        query.spelled = result::spelling_for(&query.segmentations, query.candidates.items.first());
        // 给输入日志留个摘要：上屏时才知道选了什么，这里才知道看到了什么
        // 九宫格没有切分，拼音取拼音行（首选读到的写法），云联想也用它问
        let pinyin = match (&query.correction, &query.typed_display) {
            (Some(correction), _) => correction.segmentation.joined("'"),
            (None, Some(display)) if self.nine_key => display.clone(),
            (None, _) => join_marked(&query.segmentations, &query.tail),
        };
        *self.last_query.borrow_mut() = Some(QuerySnapshot {
            scope: self.composition.scope().to_owned(),
            pinyin,
            corrected: query.correction.is_some(),
            candidates: query
                .candidates
                .items
                .iter()
                // 输入日志不记通讯录里的名字
                .filter(|c| !self.is_contact(&c.text))
                .take(QuerySnapshot::MAX_CANDIDATES)
                .map(|c| c.text.clone())
                .collect(),
            lead_sentence: query
                .candidates
                .items
                .iter()
                .find(|c| matches!(c.kind, CandidateKind::Sentence | CandidateKind::Generated))
                .map(|c| c.text.clone()),
            rescored: self.last_rescored.get(),
            choice: self.last_choice.get(),
            // 剪贴板不会进日志：判定只看键串里有没有 cb，不读剪贴板
            clipboard: crate::shortcut::clipboard::requested(self.composition.scope()),
        });
        // 繁体输出：出 Core 的最后一步才换，并记下「繁体 → 简体」给上屏还原用。
        // 放在输入日志摘要之后，日志与学习数据一律记简体
        self.traditional.apply(&mut query.candidates);
        Ok(query)
    }

    pub(super) fn query_inner(&self) -> Result<Query, ParseError> {
        let start = Instant::now();
        // 引导键辅码态里光标可能被挪到拼音中间改错字，但码段始终套在整段拼音末尾，
        // 候选与显示都不按光标截成半段（见 `problems/aux-code-follows-caret.md`）。
        let (keys, rest) = if self.aux_code.is_some() {
            (self.composition.text(), String::new())
        } else {
            (
                self.composition.scope(),
                self.marked_rest(self.composition.rest()),
            )
        };
        if self.english_mode {
            return Ok(self.query_english(keys, rest, start));
        }
        // 九宫格的数字不是英文直输段，要赶在原样上屏那条路之前分岔
        if self.nine_key {
            return Ok(self.query_nine_key(keys, rest, start));
        }
        if self.modes().is_expression(keys, self.zhuyin) {
            return Ok(self.query_expression(keys, rest, start));
        }
        if self.modes().is_question(keys, self.zhuyin) {
            return Ok(self.query_question(keys, rest, start));
        }
        if is_raw(
            keys,
            self.modes(),
            self.shuangpin.as_deref(),
            self.zhuyin,
            &self.fuzzy,
            self.direct_aux_active().then_some(self.aux_gather_key),
        ) {
            return Ok(self.query_raw(keys, rest, start));
        }
        // 形码与拼音是两条平行的管线，在进切分之前分岔。放在这里是为了让 `?` 问字与
        // `-` 直输段仍然先分派出去：形码下 `v` / `u` / `i` 是字根键，模式键已由 `modes()` 让位。
        match self.code.is_some() {
            // 只用形码：拼音侧整个不走（`[general] scheme = "none"`）
            true if !self.phonetic => Ok(self.query_code(keys, rest, start)),
            // 混输：两边都出候选
            true => self.query_mixed(keys, rest, start),
            false => self.query_phonetic(keys, rest, start),
        }
    }
}

/// 词库命中的中文候选。`aux_code` 是给壳显示的辅码：筛码时是命中当前码段的那条，没在筛码
/// （纯拼音态、辅码态空码段）时是词的首条码；没装码表或这个词没有码时是 `None`。
pub(super) fn chinese_candidate(item: &Scored<'_>, aux_code: Option<&str>) -> Candidate {
    Candidate {
        text: item.hit.text.to_owned(),
        kind: CandidateKind::Chinese,
        syllables: item.hit.syllables().map(str::to_owned).collect(),
        reading: None,
        translation: None,
        aux_code: aux_code.map(str::to_owned),
    }
}

/// 排在开头的英文候选有几条（整段是英文词、不像拼音带出的英文补全）：整句插在它们后面。
pub(super) fn leading_english(items: &[Candidate]) -> usize {
    items
        .iter()
        .take_while(|c| c.kind == CandidateKind::English)
        .count()
}
