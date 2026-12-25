//! 上屏后的联想：一个中文词上屏、组句也结束了，列出最可能接在它后面的词，点了直接上屏（手机键盘的候选条用）。
//!
//! 用户自己接过的（个人 n-gram）与语言模型里常见的接续放在一起按概率排；只给全是汉字、不超过
//! [`MAX_FOLLOW_UP_CHARS`] 个字的词。上屏的联想词照常记词频与转移，并接着推进上文，可以一路点下去。

use super::commit::LastCommit;
use super::input_log::InputSource;
use super::learning::Learner;
use super::{EXPLICIT_TRANSITION_WEIGHT, Engine};
use crate::candidate::{Candidate, CandidateKind};
use crate::sentence::Context;

/// 联想词最长几个字：再长的多半是语言模型里的短语片段，读起来不像一个词。
const MAX_FOLLOW_UP_CHARS: usize = 4;

/// 个人接续最多取次数最多的几个参与排序：「的」这类词后面会攒下几千个，全算会拖慢上屏，靠后的也排不上来。
const MAX_PERSONAL_SUCCESSORS: usize = 100;

/// 后面多半接问号的语气词。「什么」「怎么」「吧」不算：它们后面更常接着说下去或用别的标点。
const QUESTION_PARTICLES: [char; 2] = ['吗', '呢'];

impl Engine {
    /// 接在刚上屏的中文词后面的联想，最多 `limit` 个，整个词接不满时按词尾两字、一字补；上文断了（句首、标点、英文、回车上屏拼音之后）或还在组句时为空。
    /// 繁体输出开着时给繁体。
    pub fn follow_ups(&self, limit: usize) -> Vec<String> {
        if limit == 0 || !self.composition.is_empty() {
            return Vec::new();
        }
        let Some(previous) = self.chain.previous() else {
            return Vec::new();
        };
        let fits = |word: &str| {
            let chars = word.chars().count();
            (1..=MAX_FOLLOW_UP_CHARS).contains(&chars) && word.chars().all(crate::sentence::is_han)
        };
        let mut words: Vec<String> = Vec::new();
        for key in lookup_keys(previous) {
            if words.len() >= limit {
                break;
            }
            // 上文的前一个词只对整个词成立：词尾是词的一部分，它前面的字不是另一个词
            let context = if key == previous {
                self.chain.context()
            } else {
                Context::after(key)
            };
            // 多取一些：过滤掉的（标点、英文、长片段）不占名额
            for word in self.ranked_successors(context, key, limit * 4) {
                if words.len() >= limit {
                    break;
                }
                if fits(&word) && !words.contains(&word) {
                    words.push(word);
                }
            }
        }
        words
            .into_iter()
            .map(|word| self.traditional.convert(&word))
            .collect()
    }

    /// 接在 `key` 后面的词，按语言模型与个人接续合起来的概率从高到低排，与整句转换同一套插值：
    /// 个人接续按它在这个词后面占的比例算，不是接过就排最前。`context` 带着前二词时两边都看前两个词。
    fn ranked_successors(&self, context: Context<'_>, key: &str, limit: usize) -> Vec<String> {
        let model = self.language_model.as_ref();
        let personal = self.personal();
        let mut found = model.successors(key, limit);
        // 列后继只看前一个词，按再前一个词（或前一个词在句首）带来的概率变化修正；词尾的上文不成立，不修
        if self.chain.previous() == Some(key) {
            for (word, score) in &mut found {
                if let (Some(with), Some(without)) = (
                    model.log_prob_trigram(context.earlier, Some(key), word),
                    model.log_prob(Some(key), word),
                ) {
                    *score += with - without;
                }
            }
        }
        if let Some(ngram) = personal.ngram {
            let from_model = found.len();
            for (word, _) in ngram
                .successors(key)
                .into_iter()
                .take(MAX_PERSONAL_SUCCESSORS)
            {
                // 个人接续之间不会重复，只跟模型给的比
                if !found[..from_model].iter().any(|(known, _)| known == word) {
                    // 模型不认识的词只算个人那一份
                    let base = model
                        .log_prob_trigram(context.earlier, Some(key), word)
                        .unwrap_or(f64::NEG_INFINITY);
                    found.push((word.to_owned(), base));
                }
            }
        }
        for (word, score) in &mut found {
            *score = personal.blend(context, word, *score);
        }
        found.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        found.into_iter().map(|(word, _)| word).collect()
    }

    /// 是否有上文可以联想（刚上屏的是中文词、组句已经结束）。
    pub fn has_follow_up_context(&self) -> bool {
        self.composition.is_empty() && self.chain.previous().is_some()
    }

    /// 刚上屏的词以疑问语气词结尾时，建议接着上屏的问号（跟着全半角设置）；其余情况不建议标点。
    pub fn follow_up_question_mark(&self) -> Option<&'static str> {
        if !self.composition.is_empty() || !self.chain.previous()?.ends_with(QUESTION_PARTICLES) {
            return None;
        }
        let half = !self.full_width_punctuation || self.half_width_symbols.contains(&'?');
        Some(if half { "?" } else { "？" })
    }

    /// 点了联想词 `text`（[`Self::follow_ups`] 给的那份，繁体输出时是繁体）：记词频与转移、推进上文，返回交给应用的文字。
    /// 不算选词、不计键数：没有敲键。
    pub fn commit_follow_up(&mut self, text: &str) -> String {
        if text.is_empty() {
            return String::new();
        }
        let word = self
            .traditional
            .restore(text)
            .unwrap_or_else(|| text.to_owned());
        *self.last_query.borrow_mut() = None;
        self.learner.record(&Candidate {
            text: word.clone(),
            kind: CandidateKind::Chinese,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        });
        // 没有音节：联想词不参与两词自动造词（`try_auto_word` 要字数与音节数对上）
        self.record_word(&word, &[], EXPLICIT_TRANSITION_WEIGHT, false, false);
        self.recording.clear();
        self.log_commit("", &word, InputSource::FollowUp);
        self.meter_commit(&word, InputSource::FollowUp, false);
        self.remember_commit(LastCommit::plain(&word));
        self.punctuation.note_committed(&word);
        self.note_text(&word);
        self.traditional.convert(&word)
    }
}

/// 查接续用的键，从精确到宽：整个词、词尾两字、词尾一字。
fn lookup_keys(word: &str) -> impl Iterator<Item = &str> {
    let chars = word.chars().count();
    let tail = move |n: usize| {
        word.char_indices()
            .rev()
            .nth(n - 1)
            .filter(|_| chars > n)
            .map(|(at, _)| &word[at..])
    };
    std::iter::once(word).chain([2, 1].into_iter().filter_map(tail))
}
