//! 让模型直接按按键生成的整句候选：接了生成器（含章·通变）时整句以它为主，否则只在词图读不通整段时兜底。

use crate::engine::{GENERATED_LEAD_MIN_SYLLABLES, MIN_GENERATED_LETTERS};
use crate::sentence::{self, GenerationMode};
use crate::{Candidate, CandidateKind, Engine, Segmentation};

/// 新版通变词表支持的行内 ASCII 符号（与训练侧 `p2c/format.py` 一致）。
fn is_p2c_key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric()
        || matches!(
            b,
            b'\''
                | b'.'
                | b'_'
                | b'+'
                | b'-'
                | b'/'
                | b','
                | b':'
                | b';'
                | b'%'
                | b'@'
                | b'#'
                | b'&'
                | b'='
                | b'('
                | b')'
                | b'!'
                | b'?'
                | b'$'
        )
}

/// [`Engine::generated_sentence_candidates`] 的结果。
pub(in crate::engine) struct GeneratedSentences {
    /// 生成的整句与各自的 P2C 分，最好的在前。
    pub candidates: Vec<(Candidate, f64)>,
    /// 为真时排在词图整句前面，否则跟在词图第一条整句后面。
    pub lead: bool,
    pub mode: GenerationMode,
    /// 拼音干净（整段切满、没有残缺音节、没纠错），联合排序只在这时做。
    pub clean: bool,
    /// 送给生成器的按键：全拼是原样的按键，双拼 / 注音是解码后的全拼；联合排序补分要用同一串。
    pub model_keys: String,
}

impl GeneratedSentences {
    fn none() -> Self {
        Self {
            candidates: Vec::new(),
            lead: false,
            mode: GenerationMode::Full,
            clean: false,
            model_keys: String::new(),
        }
    }
}

impl Engine {
    /// 模型直接按整段按键生成的整句候选，最好的在前；不该生成或生成不出来时是空的。
    /// `lead` 为真时这些候选排在词图的整句前面，否则跟在词图第一条整句后面。
    ///
    /// 接了生成器（[`Self::generates_sentences`]）时拼音干净的输入也生成，够 [`GENERATED_LEAD_MIN_SYLLABLES`] 个音节的
    /// 排在词图前面（`sentences` 是词图给出的整句，整段就是一个词、词图不出整句时不抢那个词的位置），更短的排第二；拼音没打完（只有末尾一个残缺音节）或敲错纠正过时
    /// 词图排第一、生成的跟在后面：生成器是按敲的拼音出字的，没打完、敲错的拼音它读不准（`mingtia` / `nihooma`），
    /// 词图在那儿有补全和纠错兜着。
    ///
    /// 没接生成器时只在**词图读不通整段**时才走，三种读不通：
    ///
    /// - 最优切分里有读不完整的音节（`yongdockerbushuhenfangbian` → `yong d… o c… ke r… bu shu…`）；
    /// - 切分压根没覆盖到末尾（`woyongvscodexiedaima` 切到 `wo yong` 就停了，`v` 起不了音节）；
    /// - 拼写纠错生效了（`corrected`）——`womaileyigeiphone` 里的 `phone` 被当成敲错的 `paone`，
    ///   纠完切分就「干净」了，前两条都看不出来。纠错本来判的就是「这段不像拼音」，与这里是同一个问题。
    ///
    /// 三种都说明整段里有一截不是拼音：中英混输的英文段，或者打得太离谱。这时词图只能把那一截
    /// 硬读成拼音、丢掉后半句、或者纠成别的字，出来的必然是废话（用的哦乘客仍不熟很方便 / 我用 /
    /// 我买了一给跑呢），生成的几十毫秒花得值。
    ///
    /// 拼音本身干净的输入不走这条路：词图在那儿可靠，而且每次查询都生成会把按键回调拖垮。
    /// 漏网的是「英文词本身就是合法拼音、连纠错都不用」那种（`zhegeapihenhaoyong` 的 `api` 读成 `a pi`），
    /// 光看切分分不出来，要等整句评测给出「生成常态参与排序」的结论再说。
    ///
    /// 双拼 / 注音的按键不是模型训练时见过的那套字母：只在接了生成器、整段干净解完（没有句末英文、
    /// 没纠错、没有残缺音节）时，把解码后的全拼串送给生成器；没接生成器时不走。
    pub(in crate::engine) fn generated_sentence_candidates(
        &self,
        best: &Segmentation,
        keys: &str,
        corrected: bool,
        tail_empty: bool,
        sentences: &[Candidate],
    ) -> GeneratedSentences {
        let generator = self.generates_sentences();
        let (model_keys, mode, clean, lead) = if self.shuangpin.is_some() || self.zhuyin {
            if !generator || !tail_empty || corrected || best.incomplete_count() > 0 {
                return GeneratedSentences::none();
            }
            let pinyin = best.joined("");
            if pinyin.len() < MIN_GENERATED_LETTERS
                || !pinyin.bytes().all(|b| b.is_ascii_lowercase())
            {
                return GeneratedSentences::none();
            }
            let lead =
                !sentences.is_empty() && best.syllables.len() >= GENERATED_LEAD_MIN_SYLLABLES;
            (pinyin, GenerationMode::Full, true, lead)
        } else {
            if keys.len() < MIN_GENERATED_LETTERS
                || !keys.bytes().all(is_p2c_key_byte)
                || !keys.bytes().any(|b| b.is_ascii_alphabetic())
            {
                return GeneratedSentences::none();
            }
            // `best.letters()` 只计入切出来的字母（不含 `'`、数字或符号），全字母且切满才算完整覆盖
            let pure_lowercase = keys.bytes().all(|b| b.is_ascii_lowercase());
            let covers_all = pure_lowercase && best.letters() == keys.len();
            let incomplete = best.incomplete_count();
            let clean = incomplete == 0 && covers_all && !corrected;
            if clean && !generator {
                return GeneratedSentences::none();
            }
            let unfinished = incomplete == 1 && best.last_is_partial() && covers_all;
            let has_implied = best.syllables.iter().any(|s| s.implied.is_some());
            let abbreviated = covers_all
                && !corrected
                && (incomplete >= 2 || (incomplete == 1 && !best.last_is_partial()) || has_implied);
            let mode = if corrected {
                GenerationMode::Typo
            } else if unfinished {
                GenerationMode::Partial
            } else if abbreviated {
                GenerationMode::Abbreviated
            } else {
                GenerationMode::Full
            };
            let lead = if clean {
                !sentences.is_empty() && best.syllables.len() >= GENERATED_LEAD_MIN_SYLLABLES
            } else {
                !generator || !(unfinished || corrected || abbreviated)
            };
            (keys.to_owned(), mode, clean, lead)
        };
        let mut candidates: Vec<(Candidate, f64)> = Vec::new();
        for (text, score) in self.generated_sentences_scored_with_mode(&model_keys, mode) {
            // 一个汉字都没有的（整段被当成英文原样抄回来）不算候选：那条路英文词表那边本来就有
            if !text.chars().any(sentence::is_han) || candidates.iter().any(|(c, _)| c.text == text)
            {
                continue;
            }
            candidates.push((
                Candidate {
                    text,
                    kind: CandidateKind::Generated,
                    syllables: Vec::new(),
                    reading: None,
                    translation: None,
                    aux_code: None,
                    comment: None,
                    misreading: Vec::new(),
                },
                score,
            ));
        }
        // 异步打分器还没生成出来：把词图整句一并记下补分，生成结果回来那次查询就能直接联合排序
        if candidates.is_empty() && clean && generator && !self.language_model.is_empty() {
            let texts: Vec<&str> = sentences.iter().map(|c| c.text.as_str()).collect();
            self.prefetch_p2c_scores(&model_keys, mode, &texts);
        }
        GeneratedSentences {
            candidates,
            lead,
            mode,
            clean,
            model_keys,
        }
    }
}
