//! 拼音夹英文词的整句（中英混输）：句末英文见 [`tail`]，句首英文见 [`head`]；这里放两边共用的英文词概率、缩写识别、残缺音节通道省略代价与按方案切分。

use crate::engine::ENGLISH_ZIPF_FLOOR;
use crate::sentence::Conversion;
use crate::{Engine, Segmentation};

mod head;
mod tail;

pub(crate) use head::EnglishHead;
pub(crate) use tail::EnglishTail;
pub(in crate::engine::query) use tail::MixedTailVerdict;

/// 中英混输与纯拼音读法比分时，纯拼音里每个未打全的残缺音节（简拼，只敲声母或前缀省略韵母）
/// 享受了零成本补全韵母的便宜，统一按通道省略计一份代价（nat）。
///
/// 实测边界：
/// - `woyongmac`（1 残缺 `c…`，差 3.59）、`woxielepr`（2 残缺 `p… r…`，差 3.02）、`woairust`（2 残缺）→ 混输胜出；
/// - `bujiuss`（2 残缺 `s… s…`，差 10.77）、`fadhua`（1 残缺，差 9.12）、`huoz`（差 15.08）→ 中文简拼稳守。
const PARTIAL_SYLLABLE_OMISSION_COST: f64 = 3.8;

/// 纯拼音读法为了硬凑切分、吃掉英文段首字母改写头段边界且末尾只留下单个落单残缺音节时
/// （如 `wodeid` → `wo dei d…` 我得多、`wodeip` → `wo dei p…` 我得票）的附加跨界代价。
/// 与单残缺音节基础代价叠加后为 `7.5` nat，保证 `wodeid` / `wodeip` 稳定胜出，
/// 同时末尾多声母连续简拼（如 `bujiuss` → `bu jiu s… s…` 不就是说）不叠加跨界代价，稳守不被冷门缩写抢走。
const BOUNDARY_CROSS_PENALTY: f64 = 3.7;

/// 常见的 2 字母技术 / 日常缩写白名单（全小写有序，二分查找）：
/// 将「2 字母缩写是否有资格进入中英混输」与「词库里默认写成大写还是小写」解耦，
/// 避免 `id` / `ip` / `pr` / `ui` / `ai` 等词在词库大小写调整时整条混输通道失效，
/// 同时排除容易撞中文虚词/双声母的普通词（`to`/`it`/`in`/`is`/`on`/`go` 及低频双声母组合）。
const COMMON_TWO_LETTER_ACRONYMS: &[&str] = &[
    "2d", "3d", "4g", "5g", "ai", "ar", "cd", "ci", "cn", "db", "eu", "hd", "hk", "hr", "id", "io",
    "ip", "jp", "js", "md", "ml", "ok", "os", "pc", "pm", "pr", "py", "qa", "qr", "sd", "ts", "tv",
    "tw", "ui", "uk", "ux", "vm", "vr", "xr",
];

/// 判断一个 2 字母词是否属于可进入中英混输的缩写：
/// 命中独立白名单（不依赖词库大小写），或词库词条本身标为大写缩写；
/// 排除双叠字母（`bb`/`ss`/`xx`/`dd` 等）：这类极易撞上中文末尾叠音简拼（如 `xiaoguobb` 效果并不、`kanyixx` 看一下下）。
pub(super) fn is_two_letter_acronym(lower: &str, dict_word: Option<&str>) -> bool {
    let bytes = lower.as_bytes();
    if bytes.len() == 2 && bytes[0] == bytes[1] {
        return false;
    }
    COMMON_TWO_LETTER_ACRONYMS.binary_search(&lower).is_ok()
        || dict_word.is_some_and(|w| w.bytes().any(|b| b.is_ascii_uppercase()))
}

/// 判断一个 2–3 字母词是否属于全大写/已知缩写，用于允许像 `API`（可切 `a + pi`）这类 3 字母高频缩写
/// 参与混输比分，以及允许与整段拼写纠错竞争。
pub(super) fn is_known_acronym(lower: &str, bundled_word: Option<&str>) -> bool {
    COMMON_TWO_LETTER_ACRONYMS.binary_search(&lower).is_ok()
        || bundled_word.is_some_and(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_uppercase()))
}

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

/// 用户个人英文词表（`user_english`）里的有效使用次数在混输比分时的加成系数与上限（nat）。
///
/// 依据：对非完整拼音（或已知缩写）的个人英文词生效（排除原样上屏混入的完整拼音）；
/// 1 次约 `+1.73`、2 次 `+2.75`、3 次 `+3.47`、4+ 次封顶 `+4.0`（约略大于切换代价 `ENGLISH_SWITCH_PENALTY = 3.0`，
/// 足以抵消切换开销与低频技术词 1–3 nat 静态劣势，同时不超过单残缺跨界门槛以免压倒真实中文整词）。
const PERSONAL_ENGLISH_BONUS_SCALE: f64 = 2.5;
const PERSONAL_ENGLISH_BONUS_CAP: f64 = 4.0;

pub(super) fn personal_english_bonus(personal_uses: Option<u32>) -> f64 {
    match personal_uses {
        Some(uses) if uses > 0 => {
            (PERSONAL_ENGLISH_BONUS_SCALE * f64::from(uses).ln_1p()).min(PERSONAL_ENGLISH_BONUS_CAP)
        }
        _ => 0.0,
    }
}

/// 跨形态比分（纯拼音 vs 中英混输）里，纯拼音切分中残缺音节的统一通道省略代价：
/// - 3+ 字母英文尾 / 句首英文头：每个残缺音节（`!s.complete`）计一份 [`PARTIAL_SYLLABLE_OMISSION_COST`]；
/// - 2 字母英文尾（如 `md`/`js`/`ts`/`pr`）：若纯拼音切分尊重头尾边界（如 `woshimd → wo'shi'm'd`），
///   尾段本身就是合法的中文双声母简拼，不额外扣省略代价，避免把常见中文双声母简拼抢成英文缩写；
/// - 若纯拼音切分跨过了头/尾边界（把英文段首字母吞进前一个拼音音节，如 `wodeid → wo dei d…`），
///   且英文尾允许参与跨界竞争（`cross_boundary_eligible`），在基础代价上再叠加 [`BOUNDARY_CROSS_PENALTY`]。
///
/// `tail_boundary` 为 `Some((head_len, tail_len, cross_boundary_eligible))`（句末英文尾场景）；句首英文头传 `None`。
pub(super) fn plain_partial_omission_penalty(
    segmentation: &Segmentation,
    tail_boundary: Option<(usize, usize, bool)>,
) -> f64 {
    let incomplete = segmentation.incomplete_count();
    if incomplete == 0 {
        return 0.0;
    }
    let respects_boundary = tail_boundary.is_some_and(|(head_len, _, _)| {
        let mut offset = 0;
        segmentation.syllables.iter().any(|s| {
            offset += s.text.len();
            offset == head_len
        })
    });
    if let Some((_, tail_len, _)) = tail_boundary
        && tail_len <= crate::engine::MIN_ENGLISH_TAIL_LETTERS
        && respects_boundary
    {
        return 0.0;
    }
    let mut penalty = PARTIAL_SYLLABLE_OMISSION_COST * incomplete as f64;
    if incomplete == 1
        && segmentation.last_is_partial()
        && let Some((_, _, true)) = tail_boundary
        && !respects_boundary
    {
        penalty += BOUNDARY_CROSS_PENALTY;
    }
    penalty
}

impl Engine {
    /// 按当前输入方案（全拼或双拼）切分一段拼音，供英文尾比分、补回纯拼音候选与上屏对齐共用。
    ///
    /// 双拼有多条读法（同时接受全拼、自定义双拼一键多韵）时，有完整读法就滤掉残缺的，
    /// 并把 [`Self::best_shuangpin_reading`] 挑出的那条放到首位：下游只在和首位音节数相同的切分里比分。
    pub(in crate::engine) fn segment_for_english_tail(
        &self,
        text: &str,
    ) -> Option<Vec<Segmentation>> {
        if let Some(layout) = self.shuangpin.as_deref() {
            let (readings, best) = self.best_shuangpin_reading(layout, text)?;
            let has_complete = readings
                .iter()
                .any(|r| r.is_complete() && !r.pinyin().is_empty());
            let mut segs: Vec<Segmentation> = Vec::new();
            let mut best_seg = None;
            for (index, reading) in readings.iter().enumerate() {
                if !reading.tail().is_empty() || (has_complete && !reading.is_complete()) {
                    continue;
                }
                let Some(seg) = reading.segmentation() else {
                    continue;
                };
                let position = segs
                    .iter()
                    .position(|existing| existing.syllables == seg.syllables);
                if index == best {
                    best_seg = Some(position.unwrap_or(segs.len()));
                }
                if position.is_none() {
                    segs.push(seg);
                }
            }
            if let Some(best_seg) = best_seg {
                segs.swap(0, best_seg);
            }
            return (!segs.is_empty()).then_some(segs);
        }
        self.segment(text).ok()
    }

    /// 中英混输比分用的纯静态整句转换。双拼的切分已由 [`Self::segment_for_english_tail`] 把最优读法放在首位，
    /// 直接转它；全拼在打平的切分里挑。
    pub(super) fn best_static_conversion<'s>(
        &self,
        segmentations: &'s [Segmentation],
        whole: bool,
    ) -> Option<(&'s Segmentation, Conversion)> {
        let best = if self.shuangpin.is_some() {
            segmentations.first()?
        } else {
            self.sentence_segmentation(segmentations, true)?
        };
        Some((
            best,
            self.convert_sentence_static_guarded(best, true, whole)?,
        ))
    }
}

#[cfg(test)]
mod tests;
