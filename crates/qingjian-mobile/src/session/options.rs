//! 移动端输入法可调选项（与桌面配置与 Android `InputOptions` JSON 字段一一对应）。

use qingjian_core::{ENGLISH_CANDIDATES_MAX, FuzzyRules, Language, TraditionalVariant};
use serde::Deserialize;

/// 移动端输入选项，支持从宿主设置 JSON 一次性反序列化并同步给 `Engine`（仅在冷启动与改设置时调用，不走热路径）。
#[derive(Debug, Clone, Deserialize)]
pub struct MobileOptions {
    /// 开着的模糊音规则名列表（见 [`FuzzyRules::NAMES`]）。
    #[serde(default)]
    pub fuzzy: Vec<String>,

    /// 中文模式下标点是否出全角。
    #[serde(default = "default_true")]
    pub full_width_punctuation: bool,

    /// 数字后的点保持半角（同桌面 `[general] half_width_period_after_digit`）。
    #[serde(default = "default_true")]
    pub half_width_period_after_digit: bool,

    /// 中文键盘成对符号自动补右半边。
    #[serde(default = "default_true")]
    pub pair_punctuation: bool,

    /// 英文键盘成对符号自动补右半边。
    #[serde(default)]
    pub english_pair_punctuation: bool,

    /// 屏蔽词：候选里含有其中任何一个即过滤（对应 PC / Android `blocked`）。
    #[serde(default)]
    pub blocked: Vec<String>,

    /// 打拼音时是否混出英文词。
    #[serde(default = "default_true")]
    pub english_in_chinese: bool,

    /// 中文模式下英文候选上限（1–4）。
    #[serde(default = "default_english_max")]
    pub english_max_in_chinese: usize,

    /// 有中文候选时英文词最高排位（1–9）。
    #[serde(default = "default_english_min_pos")]
    pub english_min_position: usize,

    /// 中文候选是否始终排在英文词前面。
    #[serde(default)]
    pub chinese_first: bool,

    /// 学习语言代码（`en` / `ja` / `es` / `vi` / `de`，`off` 关闭候选译词）。
    #[serde(default = "default_learning_language")]
    pub learning_language: String,

    /// 繁体输出开着时选用的地区字形（`taiwan` / `hongkong` / `standard`）。
    #[serde(default = "default_traditional_variant")]
    pub traditional_variant: TraditionalVariant,

    /// 是否继续学习个人输入习惯。
    #[serde(default = "default_true")]
    pub learning: bool,

    /// 是否往本机生词本记录译词与例句。
    #[serde(default = "default_true")]
    pub vocabulary: bool,

    /// 是否学习连续上屏的五笔新词。
    #[serde(default = "default_true")]
    pub auto_phrase: bool,

    /// 五笔连续组词最大汉字数（2–10）。
    #[serde(default = "default_phrase_chars")]
    pub auto_phrase_max_chars: usize,

    /// 一段拼音分次选词时是否先留在组句里。
    #[serde(default = "default_true")]
    pub hold_selections: bool,

    /// 拼写纠错开关。
    #[serde(default = "default_true")]
    pub spelling_correction: bool,

    /// 常见错音容错与正音标注开关。
    #[serde(default = "default_true")]
    pub misreading_correction: bool,

    /// 零声母简写开关。
    #[serde(default)]
    pub zero_initial_abbreviation: bool,

    /// 候选末尾最多配几个 emoji（0–3）。
    #[serde(default = "default_emoji")]
    pub emoji: u8,

    /// 候选末尾最多配几个颜文字（0–3）。
    #[serde(default = "default_one")]
    pub kaomoji: u8,

    /// 候选末尾最多配几个符号（0–3）。
    #[serde(default = "default_one")]
    pub symbols: u8,

    /// 打开的随包领域词库（不含扩展名，缺省只开成语）。
    #[serde(default = "default_domains")]
    pub domains: Vec<String>,

    /// 关闭的「我的词库」与通用词库列表（不含扩展名）。
    #[serde(default)]
    pub disabled_dictionaries: Vec<String>,

    /// 中文词上屏后是否在候选条展示下一词联想。
    #[serde(default = "default_true")]
    pub follow_ups: bool,

    /// 长候选里与首选不一样的字是否用主题差异色标出（缺省开）。
    #[serde(default = "default_true")]
    pub candidate_diff_highlight: bool,
}

impl Default for MobileOptions {
    fn default() -> Self {
        Self {
            fuzzy: Vec::new(),
            full_width_punctuation: true,
            half_width_period_after_digit: true,
            pair_punctuation: true,
            english_pair_punctuation: false,
            blocked: Vec::new(),
            english_in_chinese: true,
            english_max_in_chinese: ENGLISH_CANDIDATES_MAX,
            english_min_position: 1,
            chinese_first: false,
            learning_language: "en".to_owned(),
            traditional_variant: TraditionalVariant::Taiwan,
            learning: true,
            vocabulary: true,
            auto_phrase: true,
            auto_phrase_max_chars: 4,
            hold_selections: true,
            spelling_correction: true,
            misreading_correction: true,
            zero_initial_abbreviation: false,
            emoji: 3,
            kaomoji: 1,
            symbols: 1,
            domains: default_domains(),
            disabled_dictionaries: Vec::new(),
            follow_ups: true,
            candidate_diff_highlight: true,
        }
    }
}

impl MobileOptions {
    /// 构造模糊音规则集合。
    pub fn fuzzy_rules(&self) -> FuzzyRules {
        let mut rules = FuzzyRules::default();
        for name in &self.fuzzy {
            if !rules.enable(name) {
                tracing::warn!(name, "unknown fuzzy rule ignored in MobileOptions");
            }
        }
        rules
    }

    /// 解析学习语言；`"off"` 返回 `None`，未知值回退英语。
    pub fn learning_language(&self) -> Option<Language> {
        if self.learning_language == "off" {
            return None;
        }
        Some(match self.learning_language.as_str() {
            "ja" => Language::Japanese,
            "es" => Language::Spanish,
            "vi" => Language::Vietnamese,
            "de" => Language::German,
            _ => Language::English,
        })
    }

    /// 繁体开着时使用的字形；`Off` 按台湾字形兜底。
    pub fn traditional_variant(&self) -> TraditionalVariant {
        match self.traditional_variant {
            TraditionalVariant::Off => TraditionalVariant::Taiwan,
            variant => variant,
        }
    }
}

fn default_true() -> bool {
    true
}

fn default_english_max() -> usize {
    ENGLISH_CANDIDATES_MAX
}

fn default_english_min_pos() -> usize {
    1
}

fn default_learning_language() -> String {
    "en".to_owned()
}

fn default_traditional_variant() -> TraditionalVariant {
    TraditionalVariant::Taiwan
}

fn default_phrase_chars() -> usize {
    4
}

fn default_emoji() -> u8 {
    3
}

fn default_one() -> u8 {
    1
}

fn default_domains() -> Vec<String> {
    vec!["idioms".to_owned()]
}
