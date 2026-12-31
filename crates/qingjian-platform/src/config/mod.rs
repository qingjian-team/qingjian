mod appearance;
mod apps;
mod auto_phrase;
mod aux_code;
mod blocked;
mod candidate_renderer;
mod chinese_gloss;
mod clipboard;
mod commit_key;
mod dictionaries;
mod emoji_count;
mod file;
mod font_size;
mod font_slot;
mod general;
mod highlight_keys;
mod key_combo;
mod key_hint_mode;
mod layout_mode;
mod legacy_traditional;
mod log_level;
mod model;
mod modifiers;
mod numpad_digit;
mod optional_key_combo;
mod page_keys;
mod phrases;
mod preedit_mode;
mod quick_select;
mod retired;
mod scheme;
mod shift_letter;
mod shortcut;
mod status_bar;
mod switch_key;
mod template;
mod third_input_method;
mod transfer;
mod update;

use std::collections::BTreeMap;
use std::path::Path;

use qingjian_core::FuzzyRules;
use qingjian_predict::PredictConfig;
use serde::{Deserialize, Serialize};
use toml_edit::DocumentMut;

use self::file::write_file;
use crate::error::ConfigError;

pub use appearance::Appearance;
pub use apps::{
    AppsConfig, DEFAULT_ENGLISH_CANDIDATES_ON, DEFAULT_ENGLISH_CANDIDATES_ON_LINUX,
    DEFAULT_ENGLISH_CANDIDATES_ON_MACOS, DEFAULT_ENGLISH_CANDIDATES_ON_WINDOWS,
};
pub use auto_phrase::AutoPhraseConfig;
pub use aux_code::AuxCodeConfig;
pub use blocked::{
    BLOCKED_WORDS_FILE, blocked_words_path, format_blocked_words, load_blocked_words,
    parse_blocked_words,
};
pub use candidate_renderer::CandidateRenderer;
pub use chinese_gloss::{
    CHINESE_GLOSS_FILE, chinese_gloss_path, clear_chinese_glossary, import_chinese_glossary,
    load_chinese_glossary, save_chinese_glossary,
};
pub use clipboard::{
    CLIPBOARD_HISTORY_LIMITS, ClipboardConfig, ClipboardEdge, DEFAULT_CLIPBOARD_EXCLUDED_APPS,
};
pub use commit_key::{CommitKey, CommitKeySet, CommitKeys, CommitRoute};
pub use dictionaries::{DEFAULT_DOMAINS, DictionariesConfig};
pub use emoji_count::EmojiCount;
pub use font_size::FontSize;
pub use font_slot::FontSlot;
pub use general::{
    CANDIDATE_WINDOW_SIZE_MAX, CANDIDATE_WINDOW_SIZE_MIN, DEFAULT_CANDIDATE_WINDOW_SIZE,
    DEFAULT_KEY_HINT_OPACITY, DEFAULT_PAGE_KEYS, DEFAULT_PAGE_SIZE, DEFAULT_THEME, GeneralConfig,
    LEARNING_LANGUAGE_OFF, MAX_PAGE_SIZE, PAGE_KEY_OPTIONS, UI_LANGUAGE_DEFAULT,
    UI_LANGUAGE_SYSTEM, candidate_window_scale, slot_label,
};
pub use highlight_keys::HighlightKeys;
pub use key_combo::KeyCombo;
pub use key_hint_mode::KeyHintMode;
pub use layout_mode::LayoutMode;
pub use legacy_traditional::LegacyTraditional;
pub use log_level::LogLevel;
pub use model::{LocalModel, LocalModelConfig, ModelFilesStamp, ZhiyiTier, model_dir_stamp};
pub use modifiers::Modifiers;
pub use numpad_digit::NumpadDigit;
pub use page_keys::PageKeys;
pub use phrases::{
    CUSTOM_PHRASES_FILE, export_phrases, export_phrases_tsv, import_phrases, load_phrases,
    phrases_path,
};
pub use preedit_mode::PreeditMode;
pub use qingjian_schemes::CodeRules;
pub use quick_select::QuickSelectKeys;
pub use scheme::{Scheme, scheme_name};
pub use shift_letter::ShiftLetter;
pub use shortcut::ShortcutConfig;
pub use status_bar::StatusBarConfig;
pub use switch_key::{SwitchKey, SwitchKeys};
pub use template::TEMPLATE;
pub use third_input_method::ThirdInputMethod;
pub use transfer::{export_settings, import_settings};
pub use update::{UpdateChannel, UpdateConfig};

/// 用户配置文件（TOML）。所有平台同一份格式，缺省值全部在各分节的 `Default` 里。
///
/// 配置文件是唯一事实源：菜单、设置窗口、手改文件三个入口都只写这个文件，再由壳热加载。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 五笔连续组词的开关与最大词长，不改变拼音、双拼的学习规则。
    pub auto_phrase: AutoPhraseConfig,
    /// 常规：学习语言、每页候选数、翻页键、外观。
    pub general: GeneralConfig,

    /// 自定义短语；保存和读取均检查位置冲突。读的时候写错的条目只跳过它自己（见 `phrases`）。
    #[serde(deserialize_with = "phrases::deserialize")]
    pub custom_phrases: Vec<qingjian_core::CustomPhrase>,

    /// 屏蔽词，存在同目录的 `blocked-words.tsv`（见 `blocked`）。
    #[serde(skip)]
    pub blocked_words: Vec<qingjian_core::BlockedWord>,

    /// 快捷键：前缀模式键（表达式 / 问字）与上屏译词的修饰键组合。
    pub shortcut: ShortcutConfig,

    /// 模糊音开关。
    pub fuzzy: FuzzyRules,

    /// 附加词库开关。
    pub dictionaries: DictionariesConfig,

    /// 辅码码表开关。
    pub aux_code: AuxCodeConfig,

    /// 按应用改行为（哪些应用里英文模式不给候选）。
    pub apps: AppsConfig,

    /// 云联想。
    pub predict: PredictConfig,

    /// 悬浮状态条（桌面上常驻、可拖动的中 / 英浮窗）。
    pub status_bar: StatusBarConfig,

    /// 本地整句模型。
    pub model: LocalModelConfig,

    /// 青简剪贴板（实验功能）。
    pub clipboard: ClipboardConfig,

    /// 检查更新。
    pub update: UpdateConfig,

    /// 各形码方案的按键规则（`[code.<id>]`），按方案 id；没写的方案按它自己的 `scheme.toml`。
    pub code: BTreeMap<String, CodeRules>,

    /// 按主题记住的自定义字体（`[theme_fonts]`，键为主题 id，值为字族名；空串或未写为「跟随主题」）。
    pub theme_fonts: BTreeMap<String, String>,

    /// 同上，候选里的英文字母与数字用的字体（见 [`FontSlot`]，下同）。
    pub theme_latin_fonts: BTreeMap<String, String>,

    /// 同上，拼音行用的字体。
    pub theme_preedit_fonts: BTreeMap<String, String>,

    /// 同上，译文用的字体。
    pub theme_annotation_fonts: BTreeMap<String, String>,

    /// 同上，译文里的英文字母与数字用的字体。
    pub theme_annotation_latin_fonts: BTreeMap<String, String>,

    /// 同上，序号与页码用的字体。
    pub theme_index_fonts: BTreeMap<String, String>,
}

impl Config {
    /// 用户给形码方案 `id` 改的按键规则；没改过时全是 `None`。
    pub fn code_rules(&self, id: &str) -> CodeRules {
        self.code.get(id).copied().unwrap_or_default()
    }

    /// 读配置。文件不存在按默认值（同时加载同目录的 `custom-phrases.tsv` 与 `blocked-words.tsv`）；存在但解析失败报错，不要静默吞掉用户的笔误。
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let source = match std::fs::read_to_string(path) {
            Ok(source) => source,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
                let mut config = Self::default();
                phrases::load_or_migrate(path, &mut config);
                blocked::load_or_migrate(path, &mut config);
                return Ok(config);
            }
            Err(source) => {
                return Err(ConfigError::Read {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        let mut config: Self = toml::from_str(&source).map_err(|source| ConfigError::Parse {
            path: path.to_owned(),
            source: Box::new(source),
        })?;
        phrases::load_or_migrate(path, &mut config);
        blocked::load_or_migrate(path, &mut config);
        // 配置或环境变量里的密钥登记给日志掩码；各进程都从这里加载配置，登记在这一处就够
        if let Some(key) = config.predict.resolve_api_key() {
            crate::logs::secrets::register(&key);
        }
        // 界面语言同理：输入法进程里的候选菜单、提示与设置程序都按这一项
        bamboo_slip_i18n::set_locale(config.general.ui_locale());
        Ok(config)
    }

    /// 原地改一个布尔键，见 [`Self::set_value`]。
    pub fn set_bool(path: &Path, section: &str, key: &str, value: bool) -> Result<(), ConfigError> {
        Self::set_value(path, section, key, value)
    }

    /// 原地改一个键（`[section] key = value`），其余内容、注释与顺序原样保留：
    /// 菜单和设置窗口落盘都走这里。文件不存在时从模板起步；文件有语法错误就报错不写，
    /// 不能替用户「修复」成丢了注释的文件。
    pub fn set_value(
        path: &Path,
        section: &str,
        key: &str,
        value: impl Into<toml_edit::Value>,
    ) -> Result<(), ConfigError> {
        let source = match std::fs::read_to_string(path) {
            Ok(source) => source,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => TEMPLATE.to_owned(),
            Err(source) => {
                return Err(ConfigError::Read {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        let mut document: DocumentMut = source.parse().map_err(|source| ConfigError::Edit {
            path: path.to_owned(),
            source: Box::new(source),
        })?;
        // 旧写法（外观写在 theme 里）要在改键之前认出来：写的正是 theme 时，新值会把它盖掉
        let legacy = (section == "general" && matches!(key, "appearance" | "theme"))
            .then(|| legacy_appearance(&document))
            .flatten();
        section_table(&mut document, section)[key] = toml_edit::value(value);
        if let Some(old) = legacy {
            migrate_legacy_theme(&mut document, old);
        }
        // 写临时文件再改名：输入法进程随时可能被杀，不能留半个配置文件
        write_file(path, &document.to_string())
    }

    /// 原地把一个键改成字符串数组（`[section] key = ["a", "b"]`），其余内容、注释与顺序原样保留。
    /// 设置界面改词库列表（`[dictionaries] domains` / `disabled`）走这里，[`Self::set_value`] 只能写标量。
    pub fn set_array<S: AsRef<str>>(
        path: &Path,
        section: &str,
        key: &str,
        values: &[S],
    ) -> Result<(), ConfigError> {
        let source = match std::fs::read_to_string(path) {
            Ok(source) => source,
            Err(source) if source.kind() == std::io::ErrorKind::NotFound => TEMPLATE.to_owned(),
            Err(source) => {
                return Err(ConfigError::Read {
                    path: path.to_owned(),
                    source,
                });
            }
        };
        let mut document: DocumentMut = source.parse().map_err(|source| ConfigError::Edit {
            path: path.to_owned(),
            source: Box::new(source),
        })?;
        let mut array = toml_edit::Array::new();
        for value in values {
            array.push(value.as_ref());
        }
        section_table(&mut document, section)[key] = toml_edit::value(array);
        write_file(path, &document.to_string())
    }

    /// 文件不存在时写出模板（目录一并建），返回是否写了。
    pub fn write_template_if_missing(path: &Path) -> Result<bool, ConfigError> {
        if path.exists() {
            return Ok(false);
        }
        write_file(path, TEMPLATE)?;
        Ok(true)
    }
}

/// 模板里 `appearance` 那一行上方的注释，旧配置迁移时照抄（有测试保证与 [`TEMPLATE`] 一致）。
const APPEARANCE_COMMENT: &str = "# 候选窗口外观：system 跟随系统 / light 浅色 / dark 深色\n";

/// 模板里 `theme` 那一行上方的注释，同上。
const THEME_COMMENT: &str = "# 候选窗口主题（主题 id）：qingjian 青简绿 / system-blue 系统蓝 / wechat 微信绿 / sujian 素笺 / sakura 樱花 / dafeiyu 大肥鱼 / miku 初音未来 / bocchi 波奇酱。只对青简渲染器生效\n";

/// 旧写法里 `theme` 写的外观；新写法（或没写）为 `None`。
fn legacy_appearance(document: &DocumentMut) -> Option<Appearance> {
    let value = document.get("general")?.get("theme")?.as_str()?;
    Appearance::from_key(value.trim())
}

/// 写 `appearance` 或 `theme` 时顺手迁移旧写法（2026-09-18 之前外观写在 `theme` 里，旧值是 `old`）：
/// 外观补写到 `appearance`（写的是 `theme` 时它还没有，不补就丢了），`theme` 还是外观词就换成内置主题，
/// 两行注释换成模板里的，免得手改配置的人看到「外观」注释下面是 `theme`。迁过之后 `theme` 不再是外观词，不会再迁。
fn migrate_legacy_theme(document: &mut DocumentMut, old: Appearance) {
    let Some(general) = document
        .get_mut("general")
        .and_then(toml_edit::Item::as_table_mut)
    else {
        return;
    };
    if !general.contains_key("appearance") {
        general["appearance"] = toml_edit::value(old.key());
    }
    let still_legacy = general
        .get("theme")
        .and_then(toml_edit::Item::as_str)
        .is_some_and(|value| Appearance::from_key(value.trim()).is_some());
    if still_legacy {
        general["theme"] = toml_edit::value(DEFAULT_THEME);
    }
    if let Some(mut key) = general.key_mut("theme") {
        key.leaf_decor_mut().set_prefix(THEME_COMMENT);
    }
    if let Some(mut key) = general.key_mut("appearance") {
        key.leaf_decor_mut().set_prefix(APPEARANCE_COMMENT);
    }
}

/// 原子写配置文件；数据目录还没有就先建（新账户第一次打开设置时输入法可能还没跑过）。
/// 取（没有就建）分节 `section`，`code.wubi86` 这样带点的是嵌套分节。
/// 一律建成标准表：否则 toml_edit 会写成顶层的行内表 `predict = { enabled = true }`；
/// 嵌套时外层是隐式的，文件里只出现 `[code.wubi86]`、不多出一个空的 `[code]`。
/// 用户手写的行内表（`fuzzy = { z_zh = true }`）原样转成标准表，同节其余的键都留着。
fn section_table<'a>(document: &'a mut DocumentMut, section: &str) -> &'a mut toml_edit::Table {
    let mut table = document.as_table_mut();
    let mut parts = section.split('.').peekable();
    while let Some(part) = parts.next() {
        if let Some(item) = table.get_mut(part).filter(|item| item.is_inline_table()) {
            if let Ok(mut child) = std::mem::take(item).into_table() {
                child.set_implicit(parts.peek().is_some());
                *item = toml_edit::Item::Table(child);
            }
            // `fuzzy = {` 里键后的空格属于行内写法，留着会写出 `[fuzzy ]`。
            if let Some(mut key) = table.key_mut(part) {
                key.leaf_decor_mut().clear();
            }
        }
        if !table.get(part).is_some_and(|item| item.is_table()) {
            let mut child = toml_edit::Table::new();
            child.set_implicit(parts.peek().is_some());
            table.insert(part, toml_edit::Item::Table(child));
        }
        table = table[part].as_table_mut().expect("刚确认过是表");
    }
    table
}

#[cfg(test)]
mod tests;
