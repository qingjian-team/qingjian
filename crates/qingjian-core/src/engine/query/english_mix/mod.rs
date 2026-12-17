//! 拼音夹英文词的整句（中英混输）：句末英文见 [`tail`]，句首英文见 [`head`]；这里放两边共用的英文词概率与按方案切分。

use crate::engine::{ENGLISH_ZIPF_FLOOR, MIN_PINYIN_LIKE_TAIL_LETTERS};
use crate::{Engine, Segmentation};

mod head;
mod tail;

pub(crate) use head::EnglishHead;
pub(crate) use tail::EnglishTail;

/// 中英混输与纯拼音读法比分时，纯拼音读法若靠**非末尾**且不少于 2 个残缺音节（简拼）硬拼出来
/// （如 `woairust` → `wo ai ru s… t…`、`rustkaifa` → `ru s… t… kai fa`、`woyongjson` → `wo yong j… son…`），
/// 每个残缺音节按通道省略计一份代价。
///
/// 仅对 4 字母及以上的英文段（[`MIN_PINYIN_LIKE_TAIL_LETTERS`]）生效，避免把两三字母末尾简拼误切给英文缩写
/// （如 `kanyixx` 看一下下、`meishayiss` 没啥意思是、`fadhua` 发的话）；仅末尾单个残缺音节也不扣。
const PLAIN_ABBREVIATION_PENALTY_PER_SYLLABLE: f64 = 2.5;

/// wordfreq 的 Zipf 频率（词表里 ×1000 存）换成 log 概率：Zipf z 是每十亿词里 10^z 次，即 log P = (z − 9)·ln 10。
/// 没有词频的（个人表里的词、`kubectl` 这类技术词）按 Zipf 3（百万分之一）算。
pub(crate) fn english_log_prob(frequency: Option<u32>) -> f64 {
    let zipf = frequency
        .map(|f| f64::from(f) / 1000.0)
        .filter(|z| *z > 0.0)
        .unwrap_or(ENGLISH_ZIPF_FLOOR)
        .max(ENGLISH_ZIPF_FLOOR);
    (zipf - 9.0) * std::f64::consts::LN_10
}

/// 纯拼音读法靠吃掉英文尾首字母改写头段边界、且末尾仍留下落单残缺音节时
/// （如 `wodeid` → `wo dei d…` 我得多、`wodeip` → `wo dei p…` 我得票），
/// 与全大写缩写 / 4+ 字母英文尾比分时的附加省略代价。
const BOUNDARY_CROSSED_TRAILING_PARTIAL_PENALTY: f64 = 7.5;

/// 纯拼音读法在混输比分里应扣的简拼省略代价（见 [`PLAIN_ABBREVIATION_PENALTY_PER_SYLLABLE`]）。
pub(super) fn plain_abbreviation_penalty(segmentation: &Segmentation, english_len: usize) -> f64 {
    if english_len < MIN_PINYIN_LIKE_TAIL_LETTERS {
        return 0.0;
    }
    let incomplete = segmentation.incomplete_count();
    if incomplete < 2 {
        return 0.0;
    }
    let syllables = &segmentation.syllables;
    let has_inner_incomplete = syllables
        .iter()
        .take(syllables.len().saturating_sub(1))
        .any(|s| !s.complete);
    if !has_inner_incomplete {
        return 0.0;
    }
    PLAIN_ABBREVIATION_PENALTY_PER_SYLLABLE * incomplete as f64
}

/// 句末英文比分里，纯拼音靠吃掉英文尾首字母改写头段边界、且末尾只留下单个落单残缺音节时
/// （如 `wodeid` → `wo dei d…` 我得多、`wodeip` → `wo dei p…` 我得票）的附加省略代价；
/// 末尾多个连续声母简拼（如 `bujiuss` → `bu jiu s… s…` 不就是说）不扣，避免被三字母冷门缩写（USS）抢走。
pub(super) fn boundary_crossed_partial_penalty(
    segmentation: &Segmentation,
    head_len: usize,
) -> f64 {
    if segmentation.incomplete_count() != 1 || !segmentation.last_is_partial() {
        return 0.0;
    }
    let mut offset = 0;
    let respects_head_boundary = segmentation.syllables.iter().any(|s| {
        offset += s.text.len();
        offset == head_len
    });
    if respects_head_boundary {
        0.0
    } else {
        BOUNDARY_CROSSED_TRAILING_PARTIAL_PENALTY
    }
}

impl Engine {
    /// 按当前输入方案（全拼或双拼）切分一段拼音，供英文尾比分、补回纯拼音候选与上屏对齐共用。
    pub(in crate::engine) fn segment_for_english_tail(
        &self,
        text: &str,
    ) -> Option<Vec<Segmentation>> {
        if let Some(layout) = self.shuangpin.as_deref() {
            let readings = if self.shuangpin_full_pinyin {
                layout.decode_mixed(text, &self.fuzzy)
            } else {
                vec![layout.decode_fuzzy(text, &self.fuzzy)]
            };
            let mut segs: Vec<Segmentation> = Vec::new();
            for reading in readings {
                if !reading.tail().is_empty() {
                    continue;
                }
                if let Some(seg) = reading.segmentation()
                    && !segs
                        .iter()
                        .any(|existing| existing.syllables == seg.syllables)
                {
                    segs.push(seg);
                }
            }
            return (!segs.is_empty()).then_some(segs);
        }
        self.segment(text).ok()
    }
}
