//! 键盘设置里影响候选的几项：模糊音、中文标点全半角、成对符号、打拼音时给不给英文词、学习语言、繁体字形、学习开关、附加词库、分次选词留在组句里、拼写纠错、零声母简写、上屏后联想、候选后面配几个 emoji / 颜文字 / 符号。Kotlin 按设置整份交过来。

use qingjian_core::{ENGLISH_CANDIDATES_MAX, FuzzyRules, Language, TraditionalVariant};
use serde::Deserialize;

/// 名字与 PC 配置文件一致（`[fuzzy]` 的字段、`[general]` 的同名项）。
#[derive(Debug, Deserialize)]
pub struct InputOptions {
    /// 开着的模糊音规则：`z_zh`、`an_ang` 这些（[`FuzzyRules::NAMES`]）。
    #[serde(default)]
    pub fuzzy: Vec<String>,

    /// 中文键盘的标点键出全角（，。）还是半角（,.）。
    pub full_width_punctuation: bool,

    /// 数字后的点保持半角（同 PC 的 `[general] half_width_period_after_digit`），缺省开。
    #[serde(default = "default_true")]
    pub half_width_period_after_digit: bool,

    /// 中文与日文键盘敲左括号、左引号、左书名号时连右半边一起补上（PC 的 `[general] pair_punctuation`）。
    #[serde(default = "default_true")]
    pub pair_punctuation: bool,

    /// 英文键盘的半角括号与双引号也成对（PC 的 `english_pair_punctuation`），缺省关。
    #[serde(default)]
    pub english_pair_punctuation: bool,

    /// 屏蔽词：候选里含有其中任何一个就整条不出（对应 PC 配置的同名项）。
    #[serde(default)]
    pub blocked: Vec<String>,

    /// 打拼音时也给英文词。
    pub english_in_chinese: bool,

    /// 中文模式下英文候选最多几个（1–4，同 PC 的 `[general] english_max_in_chinese`）。
    #[serde(default = "default_english_max_in_chinese")]
    pub english_max_in_chinese: usize,

    /// 有中文候选时英文词最高排到第几位（1–9，1 为不限，同 PC 的 `[general] english_min_position`）。
    #[serde(default = "default_english_min_position")]
    pub english_min_position: usize,

    /// 中文候选总排在英文词前面。
    pub chinese_first: bool,

    /// 学习语言（`en` / `ja` / `es` / `vi` / `de`，`off` 不显示译文）。
    #[serde(default = "default_learning_language")]
    pub learning_language: String,

    /// 功能面板「繁体」开着时出哪一地的字形（`taiwan` / `hongkong` / `standard`），同 PC 的 `traditional_variant`。
    #[serde(default = "default_traditional_variant")]
    pub traditional_variant: TraditionalVariant,

    /// 学习输入习惯（PC 的 `[general] learning`）：关了不再记新的，已学的照常参与排序。
    #[serde(default = "default_true")]
    pub learning: bool,
    /// 记录生词本（PC 的 `[general] vocabulary`）：关了候选旁仍显示译词，不再记生词与例句。
    #[serde(default = "default_true")]
    pub vocabulary: bool,
    /// 是否学习连续上屏的五笔新词，不改变拼音、双拼学习规则。
    #[serde(default = "default_true")]
    pub auto_phrase: bool,
    /// 五笔连续组词的最大汉字数，默认 4，应用时限制在 2～10。
    #[serde(default = "default_phrase_chars")]
    pub auto_phrase_max_chars: usize,

    /// 打开的随包领域词库（文件名不含扩展名），同 PC 的 `[dictionaries] domains`；缺省只开成语。
    #[serde(default = "default_domains")]
    pub domains: Vec<String>,

    /// 关掉的「我的词库」（导入的与词库页下载的，文件名不含扩展名），同 PC 的 `[dictionaries] disabled`。
    #[serde(default)]
    pub disabled_dictionaries: Vec<String>,

    /// 一段拼音分几次选时，选好的词先留在组句里、整段选完才上屏，退格先撤回上一次选择（PC 的 `[general] hold_selections`）。
    #[serde(default = "default_true")]
    pub hold_selections: bool,

    /// 拼写纠错（PC 的 `[general] spelling_correction`）：关了拼音只按敲的原样与模糊音读。
    #[serde(default = "default_true")]
    pub spelling_correction: bool,

    /// 常见错音容错与正音标注（PC 的 `[general] misreading_correction`），缺省开。
    #[serde(default = "default_true")]
    pub misreading_correction: bool,

    /// 零声母简写（PC 的 `[general] zero_initial_abbreviation`）：全拼下 a / e / o 代表对应零声母音节，缺省关。
    #[serde(default)]
    pub zero_initial_abbreviation: bool,

    /// 中文词上屏后候选条接着给可能跟在后面的词（#861），点了直接上屏。
    #[serde(default = "default_true")]
    pub follow_ups: bool,

    /// 长候选（4 字及以上）里与首选不一样的字用主题差异色标出（PC 的 `[general] candidate_diff_highlight`），缺省开。
    #[serde(default = "default_true")]
    pub candidate_diff_highlight: bool,

    /// 候选后面一次最多配几个 emoji（0–3，0 不配），同 PC 的 `[general] emoji`。
    #[serde(default = "default_emoji")]
    pub emoji: u8,

    /// 一次最多配几个颜文字，同 PC 的 `[general] kaomoji`。
    #[serde(default = "default_kaomoji")]
    pub kaomoji: u8,

    /// 一次最多配几个符号（约等于 ≈、alpha α），同 PC 的 `[general] symbols`。
    #[serde(default = "default_symbols")]
    pub symbols: u8,
}

/// 中文模式下英文候选的缺省上限，同 PC（[`ENGLISH_CANDIDATES_MAX`] = 4）。
pub const DEFAULT_ENGLISH_MAX_IN_CHINESE: usize = ENGLISH_CANDIDATES_MAX;

/// 有中文候选时英文词最高排到第几位的缺省与上限（1–9，1 为不限），同 PC。
pub const DEFAULT_ENGLISH_MIN_POSITION: usize = 1;
pub const MAX_ENGLISH_MIN_POSITION: usize = 9;

/// 没选过时的学习语言，同 PC。
pub const DEFAULT_LEARNING_LANGUAGE: &str = "en";

/// 没选过时的繁体字形，同 PC 设置程序「输出字形」开着时的第一档。
pub const DEFAULT_TRADITIONAL_VARIANT: TraditionalVariant = TraditionalVariant::Taiwan;

/// 缺省打开的随包领域词库，同 PC 的 `[dictionaries] domains`：成语四字全拼几乎不歧义。
pub const DEFAULT_DOMAINS: [&str; 1] = ["idioms"];

/// 候选后面最多配几个 emoji / 颜文字 / 符号的几档（0 是不配），同 PC 设置程序。
pub const EXTRA_COUNTS: [u8; 4] = [0, 1, 2, 3];

/// 没选过时一次配几个：emoji 3、颜文字与符号各 1，同 PC 的缺省。
pub const DEFAULT_EMOJI: u8 = 3;
pub const DEFAULT_KAOMOJI: u8 = 1;
pub const DEFAULT_SYMBOLS: u8 = 1;

fn default_english_max_in_chinese() -> usize {
    DEFAULT_ENGLISH_MAX_IN_CHINESE
}

fn default_english_min_position() -> usize {
    DEFAULT_ENGLISH_MIN_POSITION
}

fn default_emoji() -> u8 {
    DEFAULT_EMOJI
}

fn default_kaomoji() -> u8 {
    DEFAULT_KAOMOJI
}

fn default_symbols() -> u8 {
    DEFAULT_SYMBOLS
}

fn default_learning_language() -> String {
    DEFAULT_LEARNING_LANGUAGE.to_owned()
}

fn default_traditional_variant() -> TraditionalVariant {
    DEFAULT_TRADITIONAL_VARIANT
}

fn default_true() -> bool {
    true
}

fn default_phrase_chars() -> usize {
    4
}

fn default_domains() -> Vec<String> {
    DEFAULT_DOMAINS.map(str::to_owned).to_vec()
}

impl InputOptions {
    pub fn fuzzy_rules(&self) -> FuzzyRules {
        let mut rules = FuzzyRules::default();
        for name in &self.fuzzy {
            if !rules.enable(name) {
                tracing::warn!(name, "不认识的模糊音规则");
            }
        }
        rules
    }

    pub fn learning_language(&self) -> Option<Language> {
        learning_language(&self.learning_language)
    }

    /// 繁体开着时用的字形；写成 `off` 的按台湾。
    pub fn traditional_variant(&self) -> TraditionalVariant {
        match self.traditional_variant {
            TraditionalVariant::Off => TraditionalVariant::Taiwan,
            variant => variant,
        }
    }
}

/// 学习语言的代码：`off` 是 `None`；认不出的、写成中文的都按英语，与 PC 一致。
pub fn learning_language(code: &str) -> Option<Language> {
    if code.trim().eq_ignore_ascii_case("off") {
        return None;
    }
    match code.parse() {
        Ok(Language::Chinese) | Err(_) => Some(Language::English),
        Ok(language) => Some(language),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_counts_default_like_pc_and_can_be_turned_off() {
        let base =
            r#""full_width_punctuation":true,"english_in_chinese":true,"chinese_first":false"#;
        let options: InputOptions = serde_json::from_str(&format!("{{{base}}}")).unwrap();
        assert_eq!((options.emoji, options.kaomoji, options.symbols), (3, 1, 1));
        // 成对符号缺省同 PC：中文开、英文关；零声母简写缺省关；候选差异字高亮缺省开；英文候选上限与最高位次同 PC（4、1）
        assert!(options.pair_punctuation && !options.english_pair_punctuation);
        assert!(!options.zero_initial_abbreviation);
        assert!(options.candidate_diff_highlight);
        assert_eq!(
            (options.english_max_in_chinese, options.english_min_position),
            (4, 1)
        );
        let options: InputOptions = serde_json::from_str(&format!(
            r#"{{{base},"emoji":0,"kaomoji":0,"symbols":2,"zero_initial_abbreviation":true,"candidate_diff_highlight":false,"english_max_in_chinese":2,"english_min_position":3}}"#
        ))
        .unwrap();
        assert_eq!((options.emoji, options.kaomoji, options.symbols), (0, 0, 2));
        assert!(options.zero_initial_abbreviation);
        assert!(!options.candidate_diff_highlight);
        assert_eq!(
            (options.english_max_in_chinese, options.english_min_position),
            (2, 3)
        );
    }

    #[test]
    fn fuzzy_names_follow_pc_config() {
        let options: InputOptions = serde_json::from_str(
            r#"{"fuzzy":["z_zh","an_ang","bogus"],"full_width_punctuation":true,"english_in_chinese":true,"chinese_first":false}"#,
        )
        .unwrap();
        let rules = options.fuzzy_rules();
        assert!(rules.z_zh && rules.an_ang);
        assert!(!rules.n_l);
        assert_eq!(options.learning_language(), Some(Language::English));
    }

    #[test]
    fn learning_language_off_and_fallback() {
        assert_eq!(learning_language("off"), None);
        assert_eq!(learning_language("ja"), Some(Language::Japanese));
        assert_eq!(learning_language("fr"), Some(Language::English));
        assert_eq!(learning_language("zh"), Some(Language::English));
    }
}
