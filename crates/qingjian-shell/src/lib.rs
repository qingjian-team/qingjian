//! 输入法外壳的平台无关部分：装配 Engine、把按键与设置翻成 Engine 调用（`Session`）、
//! 候选条绘制、面板目录与学习数据的读写、主题外观与云端配置。
//! Android 经 JNI、鸿蒙经 NAPI 各自的出口层 re-export 这一份，出口层只留 JNI / NAPI 与日志。

pub mod appearance;
pub mod assembly;
pub mod cloud;
pub mod error;
pub mod frame;
pub mod handle;
pub mod options;
pub mod session;
pub mod store;
pub mod strip;
pub mod voice;

pub use assembly::{assemble, assemble_translation};
pub use cloud::{CloudSettings, test_connection};
pub use error::ShellError;
pub use frame::{Frame, FrameCandidate, FrameSense};
pub use options::InputOptions;
pub use session::Session;
pub use store::{
    CatalogSection, Choice, ClipboardItem, ClipboardRequest, CodeView, DictionaryEntry,
    DictionaryPage, DictionaryRequest, HistoryReplica, PhrasePage, PhraseRequest, PhraseRules,
    SettingChoices, ShuangpinChoice, ShuangpinKeycap, StatsCount, StatsDay, StatsDetail,
    StatsLevel, StatsSummary, StatsVocabulary, VocabularyChange, VocabularyFilter, VocabularyPage,
    VocabularyRequest, VocabularyWord, catalog, clear_learning, clipboard, clipboard_add_image,
    code_view, dictionaries, export_files, phrase_rules, phrases, setting_choices,
    shuangpin_choices, shuangpin_keycaps, stats, stats_detail, vocabulary,
};
pub use strip::{StripHit, StripMeta, StripPainter};
pub use voice::{VoiceSettings, test_voice};
