//! 整句备选策略：按音节长度递减的前台展示上限、静态备选分差与生僻硬拼过滤。

use crate::engine::keys::reads_as_typed;
use crate::engine::{Learner, SENTENCE_CANDIDATES, STATIC_ALTERNATE_SCORE_MARGIN};
use crate::sentence::{Conversion, LanguageModel};
use crate::{Candidate, CandidateKind, Engine, Segmentation, parser};

/// 按音节长度递减的前台展示整句上限：
/// - 1–2 音节：最多 1 条（词级候选优先）；
/// - 3–4 音节：最多 3 条（补齐 3 音节高频短语，如 `chenhoutai → 趁后台`）；
/// - 5 音节及以上：最多 2 条（少挤占首屏，同时保留长句价值最高的次优整句，第 3 位立刻露出拆句词）。
pub(in crate::engine) fn sentence_display_limit(syllables: usize) -> usize {
    match syllables {
        0..=2 => 1,
        3..=4 => 3,
        _ => 2,
    }
}

/// 路径里是否包含语言模型不认识的单字（用于识别强拼生僻字的低质备选路径）。
pub(super) fn has_oov_single_char(conversion: &Conversion, model: &dyn LanguageModel) -> bool {
    if model.is_empty() {
        return false;
    }
    conversion
        .words
        .iter()
        .any(|word| word.text.chars().count() == 1 && model.log_prob(None, &word.text).is_none())
}

/// 两字词库整词在这串键下至少选过这么多次，才压过本地 Viterbi 整句：既防止单次误选把上下文两字整句
///（`shiyong` 的 是用）锁死，又保证用户反复选择的两字词（`yijie` 的 已接、`weixin` 的 微信）能稳居首选。
const CHOSEN_TWO_CHAR_WORD_MIN_CHOICES: u32 = 2;

impl Engine {
    /// 整句与生成整句列表内部按选择记忆提拔：若靠后的整句或生成整句比首位选得更多
    /// （三字及以上多 1 次即胜出，两字需选满 [`CHOSEN_TWO_CHAR_WORD_MIN_CHOICES`] 次），
    /// 取选择次数最高的一条挪到首位（平手保留原序）。
    pub(super) fn promote_chosen_sentence(
        &self,
        ordered: &mut Vec<Candidate>,
        choice_of: &impl Fn(&str) -> u32,
    ) {
        let Some(lead) = ordered.first() else {
            return;
        };
        let lead_choice = choice_of(&lead.text);
        let lead_user_word = lead.kind == CandidateKind::Chinese && self.is_user_word(lead);
        let mut best_index: Option<usize> = None;
        let mut best_choice = lead_choice;
        for (index, candidate) in ordered.iter().enumerate().skip(1) {
            if !matches!(
                candidate.kind,
                CandidateKind::Sentence | CandidateKind::Generated
            ) {
                continue;
            }
            let chosen = choice_of(&candidate.text);
            let chars = candidate.text.chars().count();
            let eligible = if chars >= crate::engine::choice::CHOSEN_WORD_MIN_CHARS {
                chosen > lead_choice
            } else {
                chars == 2 && chosen >= CHOSEN_TWO_CHAR_WORD_MIN_CHOICES && chosen > lead_choice
            };
            if eligible && (!lead_user_word || chosen > lead_choice) && chosen > best_choice {
                best_choice = chosen;
                best_index = Some(index);
            }
        }
        if let Some(index) = best_index {
            let winner = ordered.remove(index);
            ordered.insert(0, winner);
        }
    }

    /// 词级首选（已确认覆盖整段输入）是否应留在本地整句前面：
    /// 高意图用户词（用户逐字造词 / 云端词）选次不低于整句即优先（立即生效）；
    /// 低意图系统自动造词、三字及以上词库词需选得比整句多才优先；
    /// 两字词库词至少选满 [`CHOSEN_TWO_CHAR_WORD_MIN_CHOICES`] 次且多于整句时优先。
    pub(in crate::engine::query) fn chosen_word_beats_sentence(
        &self,
        candidate: &Candidate,
        chosen: u32,
        lead_choice: u32,
    ) -> bool {
        if candidate.kind != CandidateKind::Chinese {
            return false;
        }
        if self.is_user_word(candidate) && !self.learner.is_auto_user_word(&candidate.text) {
            return chosen >= lead_choice;
        }
        let chars = candidate.text.chars().count();
        if chars >= crate::engine::choice::CHOSEN_WORD_MIN_CHARS {
            chosen > lead_choice
        } else {
            chars == 2 && chosen >= CHOSEN_TWO_CHAR_WORD_MIN_CHOICES && chosen > lead_choice
        }
    }

    /// 个人 n-gram 单字拼句防劫持（`youpan → 有盘` 压过未选过的词库整词 `U盘`）：
    /// 当短输入（2–3 音节）的最优路径全由单字拼成、个人 n-gram 从未见过该路径上的任何相邻词对、
    /// 用户也没在该串下选过这条整句，而纯静态模型下原本命中一个非用户主词库整词（`word_count == 1`）
    /// 且静态分明显领先单字拼句（`>= 3.0` nat，约 20 倍概率优势）时，
    /// 不让单字 unigram 泄漏出来的整句把高频主词库整词（如 `U盘` / `合适` / `始终` / `优化`）挤下首位；
    /// 而对静态本就势均力敌的常见口语双字（如 `驱邪` vs `去写`、`业态` vs `也太`）仍放行个人习惯。
    pub(super) fn learned_chars_hijack_primary_word(
        &self,
        items: &[Candidate],
        best: &crate::Segmentation,
        conversion: &Conversion,
    ) -> Option<String> {
        /// 主词库整词相对单字拼句的纯静态领先门槛（nat）：超过该分差（约 20× 静态优势）才拦截未配对的个人单字泄漏。
        const STATIC_WORD_OVER_CHARS_MARGIN: f64 = 3.0;

        let len = best.syllables.len();
        if !(2..=3).contains(&len)
            || conversion.altered()
            || conversion.word_count() < 2
            || !conversion.words.iter().all(|w| w.text.chars().count() == 1)
        {
            return None;
        }
        let ngram = self.learner.user_ngram()?;
        let keys = best.joined("");
        if self.learner.choice_weight(&keys, &conversion.text) > 0 {
            return None;
        }
        let has_seen_pair = conversion
            .words
            .windows(2)
            .any(|pair| ngram.pair(Some(&pair[0].text), &pair[1].text) > 0);
        if has_seen_pair {
            return None;
        }
        let has_whole_primary_word = items.iter().any(|c| {
            c.kind == CandidateKind::Chinese
                && c.syllables.len() == len
                && self.in_non_user_primary_dictionary(&c.text, &c.syllables)
        });
        if !has_whole_primary_word {
            return None;
        }
        let static_best = self.convert_sentence_static_guarded(best, false, false)?;
        if !static_best.has_placeholder()
            && static_best.word_count() == 1
            && self.in_non_user_primary_dictionary(&static_best.text, &static_best.syllables)
            && static_best.static_score - conversion.static_score >= STATIC_WORD_OVER_CHARS_MARGIN
        {
            Some(static_best.text)
        } else {
            None
        }
    }

    /// 纯静态备选整句（第 2、3 条）是否过弱：按不含个人加成的静态分比较，明显落后首条整句或靠模型不认识的
    /// 生僻单字强拼时裁掉，不硬凑条数挤占前排词级候选；同时也避免首条整句因一次个人 n-gram 加成把合法静态备选挤没。
    pub(super) fn is_weak_static_alternate(
        &self,
        conversion: &Conversion,
        comparable: f64,
        lead_static_score: f64,
        lead_has_oov_char: bool,
    ) -> bool {
        if comparable < lead_static_score - STATIC_ALTERNATE_SCORE_MARGIN {
            return true;
        }
        !lead_has_oov_char && has_oov_single_char(conversion, &*self.language_model)
    }
    /// 选词模型重排完按音节长度截断整句展示上限：词图交给模型的 [`CHOICE_SENTENCE_CANDIDATES`] 条多半只差一两个字，
    /// 全显示会把第一页的词挤走；5 音节及以上只留最优 2 条，第 3 位立即露出拆句词。
    /// 非拼音模式（`syllables == 0`，如九宫格）保持原上限 [`SENTENCE_CANDIDATES`]。
    ///
    /// 以下两类「另一种读法」的单一兜底备选免于被同读法配额裁掉：
    /// 1. 拼写纠错备选（`self.corrected_alternates`，如 7 音节 `meiganxiputijiaye` 的第 2 位 `没关系菩提伽耶`）；
    /// 2. 中英混输胜出时的纯拼音整句兜底（如 `woairust` 的 `1. 我爱rust` + `2. 我爱如上图`）。
    pub(in crate::engine) fn trim_sentence_alternates(
        &self,
        items: &mut Vec<Candidate>,
        syllables: usize,
    ) {
        let limit = if syllables == 0 {
            SENTENCE_CANDIDATES
        } else {
            sentence_display_limit(syllables)
        };
        let corrected = self.corrected_alternates.borrow();
        let lead_is_mixed = items
            .iter()
            .find(|c| matches!(c.kind, CandidateKind::Sentence | CandidateKind::Generated))
            .is_some_and(|c| c.text.bytes().any(|b| b.is_ascii_alphabetic()));
        let mut kept = 0;
        let mut kept_plain_fallback = false;
        items.retain(|c| {
            if !matches!(c.kind, CandidateKind::Sentence | CandidateKind::Generated) {
                return true;
            }
            if corrected.contains(&c.text) {
                return true;
            }
            if lead_is_mixed
                && kept >= 1
                && !kept_plain_fallback
                && !c.text.bytes().any(|b| b.is_ascii_alphabetic())
            {
                kept_plain_fallback = true;
                return true;
            }
            kept += 1;
            kept <= limit
        });
    }

    /// 含简拼的半打混拼（如 `bzhida` 差最后一字母 `o`）：末音节本身完整但还是更长音节的真前缀
    /// （`da` → `dao`），词级候选里是否已有主词库整词靠末音节真扩展逐音节覆盖全部输入且得分高于整句碎片。
    pub(super) fn prefix_extended_word_beats_sentence(
        &self,
        items: &[Candidate],
        best: &Segmentation,
        sentence_score: f64,
    ) -> bool {
        if reads_as_typed(best) {
            return false;
        }
        let Some(last) = best.syllables.last() else {
            return false;
        };
        if !last.complete || !parser::is_syllable_prefix(&last.text) {
            return false;
        }
        let mut patterns = best.patterns();
        let count = patterns.len();
        patterns[count - 1].complete = false;
        let log_total = (self.total_frequency() as f64).max(1.0).ln();
        items.iter().any(|c| {
            if c.kind != CandidateKind::Chinese
                || c.syllables.len() != count
                || c.syllables[count - 1].len() <= last.text.len()
                || !c
                    .syllables
                    .iter()
                    .zip(&patterns)
                    .all(|(syllable, pattern)| pattern.accepts(syllable))
            {
                return false;
            }
            let exact: Vec<_> = c
                .syllables
                .iter()
                .map(|s| qingjian_dictionary::SyllablePattern::complete(s))
                .collect();
            let Some(hit) = self
                .all_dictionaries()
                .into_iter()
                .filter(|d| !d.is_secondary())
                .find_map(|d| {
                    d.lookup_exact(&exact)
                        .into_iter()
                        .find(|m| m.text == c.text)
                })
            else {
                return false;
            };
            let word_score = self.word_log_prob(&hit, log_total)
                + crate::ranking::path_weight_bonus(self.learner.weight(&c.text), count);
            word_score > sentence_score
        })
    }
}
