//! 拼音侧的附加候选（整句、英文词与补全、快捷、emoji）按「中文优先」与否排进词级候选后面。

use crate::engine::keys::matches_patterns;
use crate::engine::query::EnglishTail;
use crate::{Candidate, CandidateKind, Engine, Segmentation, correction};

/// 排附加候选要用的查询状态，由 `query_phonetic_standard` 算好传进来。
pub(super) struct Extras<'a> {
    pub segmentations: &'a [Segmentation],

    /// 拼写纠错生效前的原始完整切分（未纠错时为空）。
    pub raw_segmentations: &'a [Segmentation],

    /// 原始输入是否无残尾。
    pub raw_tail_empty: bool,

    /// 敲的键（快捷候选按键认，双拼下也是）。
    pub keys: &'a str,

    /// 双拼 / 注音解码过。
    pub decoded: bool,

    /// 切分中间有读不通的音节。
    pub inner_unlikely: bool,

    /// 切分末尾落单一个字母。
    pub trailing_single: bool,

    /// 整段不像拼音（前两项之一）。
    pub unlikely: bool,

    /// 没有走拼写纠错。
    pub clean: bool,

    /// 切分吃满整段，没有解不动的尾巴。
    pub tail_empty: bool,

    pub english_tail: Option<&'a EnglishTail>,

    /// 句末英文胜出，拼音候选只按头段算。
    pub head_wins: bool,
}

impl Engine {
    pub(super) fn insert_phonetic_extras(&self, items: &mut Vec<Candidate>, extras: &Extras<'_>) {
        // 词级已有整词逐音节覆盖全部输入（`veg` → 这个、`shij` → 时间、`wsm` → 为什么）：
        // 双拼 / 注音末尾落单键不是拼错，英文既不抢第一也不补全；
        // 全拼下仅末尾落单声母（前全后简，`shij`/`wod`/`dans`）时精确英文词（`key`/`went`）照旧，
        // 但非精确英文补全不当首候选、也不出补全；纯简拼（`wsm`/`csh`）的非精确补全同样不抢中文首位
        let has_whole_word = extras
            .segmentations
            .first()
            .is_some_and(|best| has_whole_word(items, best));
        let decoded_covered = extras.decoded
            && correction::trailing_single_letter(extras.segmentations.first())
            && has_whole_word;
        let suppress_completions =
            !extras.decoded && !extras.inner_unlikely && extras.trailing_single && has_whole_word;
        let english_unlikely = extras.unlikely && !decoded_covered;
        let insert_sentence = |items: &mut Vec<Candidate>| {
            self.insert_sentence(
                items,
                extras.segmentations,
                extras.clean,
                extras.tail_empty,
                extras.english_tail.filter(|_| extras.clean),
                extras.head_wins,
            );
        };
        let insert_english = |items: &mut Vec<Candidate>| {
            self.insert_english(
                items,
                english_unlikely,
                has_whole_word,
                suppress_completions,
            );
        };
        // 中文优先：整句先进去占第一，英文词紧跟其后（第二）；关掉时英文词先进、整句排在开头的英文后面
        if self.chinese_first {
            insert_sentence(items);
            insert_english(items);
        } else {
            insert_english(items);
            insert_sentence(items);
        }
        // 整句也是中文：英文候选按 `english_min_position` 让位（缺省不限制）
        self.place_english(items);
        // 常见错音容错：严格压在合法整词之后、长补全与单字之前，排在 emoji 之前以免挤开首位词的配图
        self.insert_phonetic_misreadings(
            items,
            extras.segmentations,
            extras.raw_segmentations,
            extras.raw_tail_empty,
        );
        // 快捷候选按敲的键认（`rq` 日期），双拼下也是
        self.insert_shortcuts(items, extras.keys);
        self.insert_emoji(items);
        self.insert_keyword_shortcuts(items);
    }
}

/// 词级候选里有没有一个词逐音节盖满整段切分。
fn has_whole_word(items: &[Candidate], best: &Segmentation) -> bool {
    let patterns = best.patterns();
    items
        .iter()
        .any(|c| c.kind == CandidateKind::Chinese && matches_patterns(&c.syllables, &patterns))
}
