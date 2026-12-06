//! 拼音夹英文词的整句（中英混输）：句末英文见 [`tail`]，句首英文见 [`head`]；这里放两边共用的英文词概率与按方案切分。

use crate::engine::ENGLISH_ZIPF_FLOOR;
use crate::{Engine, Segmentation};

mod head;
mod tail;

pub(crate) use head::EnglishHead;
pub(crate) use tail::EnglishTail;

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
