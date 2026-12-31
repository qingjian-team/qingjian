//! 平台层共用的、与具体窗口系统无关的部分：配置文件，以及将来 Core 与壳之间的协议类型。
//!
//! 这里的类型必须可序列化：macOS / Linux 上 Core 与壳同进程，Windows 上 Core 在独立
//! Server 进程，同一套类型两边都用。

pub mod aux_schemes;
pub mod candidate_menu;
pub mod code_schemes;
pub mod code_tables;
mod config;
pub mod dirs;
mod error;
pub mod extra_dictionaries;
pub mod glyph_locale;
mod i18n;
pub mod input_indicator;
pub mod logs;
#[cfg(windows)]
pub mod monitor;
#[cfg(windows)]
pub mod pipe;
pub mod placement;
pub mod pronunciations;
pub mod protocol;
pub mod resources;
mod scheme;
pub mod shuangpin_schemes;
mod user_dirs;

pub use config::{
    Appearance, AppsConfig, AutoPhraseConfig, AuxCodeConfig, BLOCKED_WORDS_FILE,
    CANDIDATE_WINDOW_SIZE_MAX, CANDIDATE_WINDOW_SIZE_MIN, CHINESE_GLOSS_FILE,
    CLIPBOARD_HISTORY_LIMITS, CUSTOM_PHRASES_FILE, CandidateRenderer, ClipboardConfig,
    ClipboardEdge, CodeRules, CommitKey, CommitKeySet, CommitKeys, CommitRoute, Config,
    DEFAULT_CANDIDATE_WINDOW_SIZE, DEFAULT_CLIPBOARD_EXCLUDED_APPS, DEFAULT_DOMAINS,
    DEFAULT_ENGLISH_CANDIDATES_ON, DEFAULT_ENGLISH_CANDIDATES_ON_LINUX,
    DEFAULT_ENGLISH_CANDIDATES_ON_MACOS, DEFAULT_ENGLISH_CANDIDATES_ON_WINDOWS,
    DEFAULT_KEY_HINT_OPACITY, DEFAULT_PAGE_KEYS, DEFAULT_PAGE_SIZE, DEFAULT_THEME,
    DictionariesConfig, EmojiCount, FontSize, FontSlot, GeneralConfig, HighlightKeys, KeyCombo,
    KeyHintMode, LEARNING_LANGUAGE_OFF, LayoutMode, LocalModel, LocalModelConfig, LogLevel,
    MAX_PAGE_SIZE, ModelFilesStamp, Modifiers, NumpadDigit, PAGE_KEY_OPTIONS, PageKeys,
    PreeditMode, QuickSelectKeys, Scheme, ShiftLetter, ShortcutConfig, SwitchKey, SwitchKeys,
    ThirdInputMethod, UI_LANGUAGE_DEFAULT, UI_LANGUAGE_SYSTEM, UpdateChannel, UpdateConfig,
    ZhiyiTier, blocked_words_path, candidate_window_scale, chinese_gloss_path,
    clear_chinese_glossary, export_phrases, export_phrases_tsv, export_settings,
    format_blocked_words, import_chinese_glossary, import_phrases, import_settings,
    load_blocked_words, load_chinese_glossary, load_phrases, model_dir_stamp, parse_blocked_words,
    phrases_path, save_chinese_glossary, scheme_name, slot_label,
};
pub use error::ConfigError;
pub use scheme::{PreparedScheme, SchemeMeta, SchemeSlot};
pub use user_dirs::UserDirs;
