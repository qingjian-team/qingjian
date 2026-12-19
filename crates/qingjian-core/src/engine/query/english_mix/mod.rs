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
mod tests {
    use qingjian_dictionary::{Dictionary, WordList};

    use super::*;
    use crate::Learner;
    use crate::sentence::LanguageModel;

    #[test]
    fn acronym_whitelist_is_sorted_and_excludes_common_function_words() {
        assert!(COMMON_TWO_LETTER_ACRONYMS.windows(2).all(|w| w[0] < w[1]));
        for acronym in ["id", "ip", "pr", "ai", "ui", "os"] {
            assert!(is_two_letter_acronym(acronym, Some(acronym)));
        }
        for common in ["to", "it", "in", "is", "on", "go", "at", "do"] {
            assert!(!is_two_letter_acronym(common, Some(common)));
        }
    }

    #[test]
    fn lowercase_id_acronym_and_three_letter_api_compete_in_english_mix() {
        struct Lm;
        impl LanguageModel for Lm {
            fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
                match (previous, word) {
                    (None, "我的") => Some(-7.3),
                    (None, "我") => Some(-5.0),
                    (Some("我"), "得") => Some(-6.0),
                    (Some("得"), "多") => Some(-6.1),
                    (Some("我的"), "阿") => Some(-12.0),
                    (Some("阿"), "皮") => Some(-10.0),
                    _ => None,
                }
            }
        }
        let dict = Dictionary::parse(
            "我的\two de\t500000\n我\two\t900000\n的\tde\t800000\n得\tdei\t200000\n多\tduo\t200000\n阿\ta\t10000\n皮\tpi\t10000\n",
        )
        .unwrap();
        // 故意把词表里的 `id` 写成小写，验证 2 字母缩写识别不再耦合词库大小写；
        // 同时验证 3 字母全大写缩写 `API`（虽可切 `a pi`）仍可进入混输比分赢过「我的阿皮」。
        let english = WordList::parse("id\tid\t4610\nAPI\tapi\t4500\n").unwrap();
        let mut engine = Engine::new(dict)
            .with_language_model(Box::new(Lm))
            .with_english(english);

        engine.set_input("wodeid");
        assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的id");

        engine.set_input("wodeapi");
        assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的API");
    }

    #[test]
    fn shifted_compose_letters_adapt_case_in_mixed_tail_and_head() {
        let dict = Dictionary::parse("我的\two de\t500000\n浏览器\tliu lan qi\t50000\n").unwrap();
        let english =
            WordList::parse("ID\tid\t4610\nrust\trust\t4300\nFirefox\tfirefox\t4500\n").unwrap();
        let mut engine = Engine::new(dict).with_english(english);

        // 未按 Shift：保留词表默认规范写法
        engine.set_input("wodeid");
        assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的ID");

        // 主动按 Shift 敲出 `wodeId`：尊重用户显式大小写
        engine.clear();
        for ch in "wode".chars() {
            engine.push(ch);
        }
        engine.composition.push_shifted('I');
        engine.push('d');
        assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的Id");

        // 主动按 Shift 敲出 `wodeRUST`：全大写
        engine.clear();
        for ch in "wode".chars() {
            engine.push(ch);
        }
        for ch in "RUST".chars() {
            engine.composition.push_shifted(ch);
        }
        assert_eq!(engine.query().unwrap().candidates.items[0].text, "我的RUST");

        // 句首英文头主动按 Shift 敲 `FIREFOXliulanqi`：整句和英文头候选都尊重显式大写
        engine.clear();
        for ch in "FIREFOX".chars() {
            engine.composition.push_shifted(ch);
        }
        for ch in "liulanqi".chars() {
            engine.push(ch);
        }
        let items = engine.query().unwrap().candidates.items;
        assert_eq!(items[0].text, "FIREFOX浏览器");
        assert!(items.iter().any(|c| c.text == "FIREFOX"));
    }

    #[test]
    fn trailing_two_initials_are_not_penalized_into_two_letter_acronym() {
        struct Lm;
        impl LanguageModel for Lm {
            fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
                match (previous, word) {
                    (None, "我是") => Some(-7.5),
                    (Some("我是"), "没得") => Some(-9.5),
                    (Some("我是"), "买的") => Some(-10.0),
                    _ => None,
                }
            }
            fn is_empty(&self) -> bool {
                false
            }
        }
        let dict =
            Dictionary::parse("我是\two shi\t500000\n没得\tmei de\t100000\n买的\tmai de\t80000\n")
                .unwrap();
        let english = WordList::parse("MD\tmd\t4500\n").unwrap();
        let mut engine = Engine::new(dict)
            .with_language_model(Box::new(Lm))
            .with_english(english);
        engine.set_input("woshimd");
        let top = engine.query().unwrap().candidates.items[0].text.clone();
        assert_eq!(
            top, "我是没得",
            "尊重边界的末尾双声母简拼（wo'shi'm'd）不得因 2 字母缩写罚分变成「我是MD」"
        );
    }

    #[test]
    fn personal_english_and_split_mixed_selection_make_duanhash_learnable() {
        use std::collections::HashMap;

        #[derive(Default)]
        struct MixedLearning {
            counts: HashMap<String, u32>,
            choices: HashMap<(String, String), u32>,
            english_counts: HashMap<String, u32>,
            english_list: Option<WordList>,
        }
        impl MixedLearning {
            fn rebuild_english(&mut self) {
                let tsv: String = self
                    .english_counts
                    .iter()
                    .map(|(w, &c)| format!("{w}\t{}\t{c}\n", w.to_ascii_lowercase()))
                    .collect();
                self.english_list = (!tsv.is_empty()).then(|| WordList::parse(&tsv).unwrap());
            }
        }
        impl crate::Learner for MixedLearning {
            fn record(&mut self, candidate: &crate::Candidate) {
                *self.counts.entry(candidate.text.clone()).or_default() += 1;
            }
            fn weight(&self, text: &str) -> u32 {
                self.counts.get(text).copied().unwrap_or(0)
            }
            fn record_choice(&mut self, input: &str, _reading: &str, text: &str) {
                *self
                    .choices
                    .entry((input.to_owned(), text.to_owned()))
                    .or_default() += 1;
            }
            fn unrecord_choice(&mut self, input: &str, _reading: &str, text: &str) {
                if let Some(c) = self.choices.get_mut(&(input.to_owned(), text.to_owned())) {
                    *c = c.saturating_sub(1);
                }
            }
            fn choice_weight(&self, input: &str, text: &str) -> u32 {
                self.choices
                    .get(&(input.to_owned(), text.to_owned()))
                    .copied()
                    .unwrap_or(0)
            }
            fn has_choices_for(&self, input: &str) -> bool {
                self.choices.iter().any(|((k, _), &v)| k == input && v > 0)
            }
            fn learn_english(&mut self, word: &str) {
                *self.english_counts.entry(word.to_owned()).or_default() += 1;
                self.rebuild_english();
            }
            fn user_english(&self) -> Option<&WordList> {
                self.english_list.as_ref()
            }
        }

        struct Lm;
        impl LanguageModel for Lm {
            fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
                match (previous, word) {
                    (None, "断崖式") => Some(-14.0),
                    (None, "段") => Some(-9.5),
                    (None, "短") => Some(-10.0),
                    _ => None,
                }
            }
            fn is_empty(&self) -> bool {
                false
            }
        }

        let dict = Dictionary::parse(
            "断崖式\tduan ya shi\t50000\n段\tduan\t80000\n短\tduan\t60000\n哈\tha\t5000\n是\tshi\t50000\n",
        )
        .unwrap();
        let english = WordList::parse("hash\thash\t3600\n").unwrap();
        let mut engine = Engine::new(dict)
            .with_language_model(Box::new(Lm))
            .with_english(english)
            .with_learner(Box::new(MixedLearning::default()));

        // 冷启动：静态下「断崖式」领先「段hash」，且未学过 `hash` 时不强塞混输
        engine.set_input("duanhash");
        let cold: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .map(|c| c.text)
            .collect();
        assert_eq!(cold[0], "断崖式");

        // 1. 用户手动分两步在 `duanhash` 里选「短」+「hash」
        let duan = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "短")
            .unwrap();
        engine.commit(&duan);
        let hash = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "hash")
            .unwrap();
        assert_eq!(engine.commit(&hash), "短hash");

        // 下次再打 `duanhash`，直接记住「短hash」并排第 1 位
        engine.set_input("duanhash");
        let learned_top = engine.query().unwrap().candidates.items[0].text.clone();
        assert_eq!(
            learned_top, "短hash",
            "同段手选「短」+「hash」后，下次打 duanhash 应直接出「短hash」"
        );

        // 2. 如果紧接着退格删掉并改打 `duanhash` 选「断崖式」，应撤回「短hash」的选择记忆
        engine.clear();
        for _ in 0..4 {
            engine.note_backspace();
        }
        engine.set_input("duanhash");
        let plain_cand = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "断崖式")
            .unwrap();
        engine.commit(&plain_cand);
        assert_eq!(
            engine.learner.choice_weight("duanhash", "短hash"),
            0,
            "退格撤回后中英组合选择记忆应归零"
        );

        // 3. 即使没选过 `duanhash` 组合，只要用户至少打过 2 次 `hash`（进了个人英文词表）且选过 `短`，
        // 再次打 `duanhash` 时 `短hash` 也会作为备选（或经个人英文加成直接胜出）出现
        engine.clear();
        engine.set_input("hash");
        let hash_again = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .find(|c| c.text == "hash")
            .unwrap();
        engine.commit(&hash_again);

        engine.set_input("duanhash");
        let items: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .take(2)
            .map(|c| c.text)
            .collect();
        assert!(
            items.iter().any(|t| t == "短hash"),
            "学过至少 2 次个人英文词 hash 后，duanhash 前两位应出现「短hash」: {items:?}"
        );
    }

    #[test]
    fn personal_pinyin_like_english_does_not_hijack_nailong_or_gangwangshuole() {
        // 个人英文词表里混进了完整拼音（如 `long`、`shuole`）且非已知缩写时，
        // 既不拿个人加成、也不补第 2 位混输备选；`nailong` 与 `gangwangshuole` 的首位与第 2 位都不得被混输占掉。
        struct PollutedPersonal(WordList);
        impl Learner for PollutedPersonal {
            fn record(&mut self, _candidate: &crate::Candidate) {}
            fn weight(&self, _text: &str) -> u32 {
                0
            }
            fn user_english(&self) -> Option<&WordList> {
                Some(&self.0)
            }
        }
        struct Lm;
        impl LanguageModel for Lm {
            fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
                match (previous, word) {
                    (None, "奶龙") => Some(-11.0),
                    (None, "乃") => Some(-10.0),
                    (None, "刚") => Some(-6.0),
                    (Some("刚"), "忘") => Some(-5.0),
                    (Some("忘"), "说了") => Some(-5.0),
                    (None, "钢网") => Some(-10.5),
                    (Some("钢网"), "说了") => Some(-9.5),
                    _ => None,
                }
            }
            fn is_empty(&self) -> bool {
                false
            }
        }

        let dict = Dictionary::parse(
            "奶龙\tnai long\t50000\n奶\tnai\t30000\n乃\tnai\t20000\n龙\tlong\t40000\n\
             刚\tgang\t50000\n忘\twang\t40000\n说了\tshuo le\t60000\n钢网\tgang wang\t20000\n",
        )
        .unwrap();
        let shipped = WordList::parse("long\tlong\t5400\n").unwrap();
        let personal = WordList::parse("long\tlong\t5\nshuole\tshuole\t5\n").unwrap();
        let mut engine = Engine::new(dict)
            .with_language_model(Box::new(Lm))
            .with_english(shipped)
            .with_learner(Box::new(PollutedPersonal(personal)));

        for (input, expected_top) in [("nailong", "奶龙"), ("gangwangshuole", "刚忘说了")] {
            engine.set_input(input);
            let top2: Vec<String> = engine
                .query()
                .unwrap()
                .candidates
                .items
                .into_iter()
                .take(2)
                .map(|c| c.text)
                .collect();
            assert_eq!(
                top2[0], expected_top,
                "{input} 首位不应被混输占掉: {top2:?}"
            );
            assert!(
                top2.iter()
                    .all(|t| !t.bytes().any(|b| b.is_ascii_alphabetic())),
                "{input} 前两位均不应出现混输候选: {top2:?}"
            );
        }
    }

    #[test]
    fn personal_only_english_kubectl_wins_and_typo_xainzai_checked() {
        struct PersonalOnly(WordList);
        impl Learner for PersonalOnly {
            fn record(&mut self, _candidate: &crate::Candidate) {}
            fn weight(&self, _text: &str) -> u32 {
                0
            }
            fn user_english(&self) -> Option<&WordList> {
                Some(&self.0)
            }
        }
        struct Lm;
        impl LanguageModel for Lm {
            fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
                match (previous, word) {
                    (None, "用") => Some(-6.5),
                    (None, "我") => Some(-5.0),
                    (Some("我"), "现在") => Some(-5.5),
                    (None, "现在") => Some(-6.5),
                    _ => None,
                }
            }
            fn is_empty(&self) -> bool {
                false
            }
        }

        let dict = Dictionary::parse(
            "用\tyong\t60000\n我\two\t90000\n现在\txian zai\t70000\n现\txian\t30000\n在\tzai\t80000\n",
        )
        .unwrap();
        let personal = WordList::parse("kubectl\tkubectl\t5\nxainzai\txainzai\t5\n").unwrap();
        let mut engine = Engine::new(dict)
            .with_language_model(Box::new(Lm))
            .with_english(WordList::parse("rust\trust\t5000\n").unwrap())
            .with_learner(Box::new(PersonalOnly(personal)));

        // 随包词表未收的个人英文词 `kubectl` 与随包词同等对待，`yongkubectl` 首位直接出「用kubectl」
        engine.set_input("yongkubectl");
        let kubectl_top = engine.query().unwrap().candidates.items[0].text.clone();
        assert_eq!(kubectl_top, "用kubectl");

        // 个人表里混入敲错的 `xainzai` 时，整段拼写纠错 `woxianzai` 仍压过混输，`woxainzai` 前两位不出「我xainzai」
        engine.set_input("woxainzai");
        let xainzai_top2: Vec<String> = engine
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .take(2)
            .map(|c| c.text)
            .collect();
        assert_eq!(xainzai_top2, ["我现在", "我"]);
    }

    #[test]
    fn personal_english_fallback_requires_two_uses_and_close_score() {
        struct PersonalUses(WordList);
        impl Learner for PersonalUses {
            fn record(&mut self, _candidate: &crate::Candidate) {}
            fn weight(&self, _text: &str) -> u32 {
                0
            }
            fn user_english(&self) -> Option<&WordList> {
                Some(&self.0)
            }
        }
        struct Lm;
        impl LanguageModel for Lm {
            fn log_prob(&self, previous: Option<&str>, word: &str) -> Option<f64> {
                match (previous, word) {
                    // `youpan`：硬劈 `yo + upan` 静态惨败（落后 > 11 nat）
                    (None, "又胖") => Some(-9.0),
                    (None, "优盘") => Some(-9.5),
                    (None, "有盘") => Some(-10.0),
                    (None, "哟") => Some(-10.5),
                    (None, "有") => Some(-5.5),
                    (Some("有"), "盘") => Some(-6.0),
                    // `duanhash`：中文三字句略领先于混输（落差约 1.9～2.9 nat，在 4.5 nat 惜败区间内）
                    (None, "段") => Some(-7.5),
                    (None, "断") => Some(-5.0),
                    (None, "哈") => Some(-8.0),
                    (None, "是") => Some(-8.0),
                    (Some("断"), "哈") => Some(-5.0),
                    (Some("哈"), "是") => Some(-4.5),
                    _ => None,
                }
            }
            fn is_empty(&self) -> bool {
                false
            }
        }

        let make_engine = |word: &str, uses: u32| {
            let dict = Dictionary::parse(
                "又胖\tyou pan\t60000\n优盘\tyou pan\t50000\n有盘\tyou pan\t30000\n\
                 哟\tyo\t40000\n有\tyou\t80000\n盘\tpan\t40000\n\
                 段\tduan\t60000\n断\tduan\t50000\n哈\tha\t20000\n是\tshi\t50000\n",
            )
            .unwrap();
            let personal = WordList::parse(&format!("{word}\t{word}\t{uses}\n")).unwrap();
            Engine::new(dict)
                .with_language_model(Box::new(Lm))
                .with_english(WordList::parse("hash\thash\t3600\n").unwrap())
                .with_learner(Box::new(PersonalUses(personal)))
        };

        // 1. 惨败硬劈：`upan` 即使在个人表里用过 1 次、2 次甚至 5 次，`youpan` 前 3 位都不得出现「哟upan」
        for uses in [1, 2, 5] {
            let mut engine = make_engine("upan", uses);
            engine.set_input("youpan");
            let top3: Vec<String> = engine
                .query()
                .unwrap()
                .candidates
                .items
                .into_iter()
                .take(3)
                .map(|c| c.text)
                .collect();
            assert!(
                top3.iter()
                    .all(|t| !t.bytes().any(|b| b.is_ascii_alphabetic())),
                "youpan 硬劈惨败时即使 upan 用过 {uses} 次也不应出现混输: {top3:?}"
            );
        }

        // 2. 惜败场景：`hash` 只用过 1 次时不兜底，`duanhash` 前 3 位不出现混输
        let mut once = make_engine("hash", 1);
        once.set_input("duanhash");
        let top3_once: Vec<String> = once
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .take(3)
            .map(|c| c.text)
            .collect();
        assert!(
            top3_once
                .iter()
                .all(|t| !t.bytes().any(|b| b.is_ascii_alphabetic())),
            "hash 只用过 1 次时 duanhash 前 3 位不应出现兜底混输: {top3_once:?}"
        );

        // 3. 惜败场景：`hash` 用过 2 次且分差在上限内时，可兜底出现在前 3 位
        let mut twice = make_engine("hash", 2);
        twice.set_input("duanhash");
        let top3_twice: Vec<String> = twice
            .query()
            .unwrap()
            .candidates
            .items
            .into_iter()
            .take(3)
            .map(|c| c.text)
            .collect();
        assert!(
            top3_twice.iter().any(|t| t == "断hash" || t == "段hash"),
            "hash 用过 2 次且惜败时 duanhash 前 3 位应允许出现兜底混输: {top3_twice:?}"
        );
    }
}
