//! Engine：Core 对外的唯一门面。
//!
//! 平台层只跟这里打交道：喂按键、拿候选、上屏。翻译与学习通过 trait 注入，
//! 默认实现都是空操作，所以单元测试和 CLI 不需要真实词典也能跑。

mod alignment;
mod annotation;
mod aux_code;
mod backspace;
mod candidate_menu;
mod caret;
mod choice;
mod code_keys;
mod commit;
mod composing;
mod contacts;
mod correcting;
mod decoded;
mod dictionaries;
mod extras;
mod follow_up;
mod gloss;
mod held;
mod input_log;
mod key_hint;
mod learning;
mod marked;
mod mode_keys;
mod pairing;
mod panel;
pub(crate) mod prediction;
mod privacy;
mod query;
mod raw;
mod reading;
mod rescoring;
mod session;
mod setup;
mod spacing;
mod statistics;
mod timings;
mod translator;
mod vocabulary;
mod voice;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use qingjian_dictionary::{AuxCodeLookup, Dictionary, WordList};

pub use alignment::Alignment;
pub use annotation::AnnotationReport;
pub use aux_code::is_valid_aux_code_key;
pub use backspace::Backspace;
pub use choice::{CharTable, ChoiceModel, ChoiceScore, ChoiceTier};
pub use commit::{LastCommit, Transition};
pub use gloss::{FilledGloss, GlossFiller, NoGlossFiller};
pub use input_log::{
    ChoiceNote, CommitEntry, INPUT_LOG_VERSION, InputLogEntry, InputLogger, InputSource,
    LOGGED_CANDIDATES, NoInputLogger,
};
pub use learning::{Forgotten, Learner, NoLearner};
pub use marked::{AuxSegment, MarkedKind, MarkedSegment};
pub use mode_keys::{ModeKeys, QUESTION_PREFIX};
pub use prediction::{
    CloudWord, NoPredictor, Prediction, PredictionKind, PredictionPolicy, PredictionRequest,
    Predictor, SurroundingText,
};

pub use query::Query;
pub use raw::RawPreedit;
pub use rescoring::Wake;
pub use session::EngineSession;
pub use statistics::{BOOKS, Book, NoUsageMeter, Usage, UsageMeter, UsageSummary, book_scale};
pub use timings::Timings;
pub use translator::{NoTranslator, Translator};
pub use vocabulary::{
    Encounter, FRESH_UNTIL, LevelCount, NoVocabularyTracker, VocabularySummary, VocabularyTracker,
};

use crate::candidate::Language;
use crate::code_scheme::CodeScheme;
use crate::composition::Composition;
use crate::correction::{Correction, TypoCosts};
use crate::emoji::EmojiTable;
use crate::fuzzy::FuzzyRules;
use crate::history::InputHistory;
use crate::nine_key::Keypad;
use crate::panel::{NoPanelHistory, PanelGroup, PanelHistory, SymbolPanel, TranslationCache};
use crate::parser::{self, ParseError, Segmentation};
use crate::punctuation::Punctuation;
use crate::sentence::{self, Interpolation, LanguageModel, NoLanguageModel, SentenceScorer};
use crate::shuangpin::Layout;
use crate::traditional::Traditional;

use commit::CommitChain;

pub struct Engine {
    /// 静态词库。
    dictionary: Dictionary,

    /// 译文提供方，缺省为 [`NoTranslator`]。
    translator: Box<dyn Translator>,

    /// 前缀模式键（表达式 / 问字）。
    modes: ModeKeys,

    /// 辅码态是否「只调顺序、不筛候选」（配置 `[general] aux_code_weighting`，缺省关）。
    aux_weighting: bool,
    /// 单打日历缩写时整组是否压到词前面（配置 `[general] calendar_shortcuts_first`，缺省不压）。
    calendar_group_first: bool,
    /// `u` 模式候选旁看不看那行笔顺 / 读音小字（配置 `[general] u_mode_stroke_hint`，缺省看）。
    u_stroke_hint: bool,

    /// 附加词库（领域词库、用户导入的），与主词库一起查词、一起进整句词图；不参与语言模型（它们没有 bigram，
    /// 走词频兜底）。壳按用户目录 `dicts/` 与配置 `[dictionaries]` 装配。
    extra_dictionaries: Vec<Dictionary>,

    /// 从三元模型词表补出的词（补充词库），壳在接上三元模型时装配。单放一格：附加词库随导入 / 开关整个换掉，它不跟着换。
    model_words: Option<Dictionary>,

    /// 内置的符号、emoji 名字（尖括号、笑死），带上 emoji 表时启用：词库里没有它们，不收就打不出这个词、也就配不上符号。
    companion_words: Option<&'static Dictionary>,

    /// 英文候选的释义（英→中），缺省为 [`NoTranslator`]。英文候选的辅助语言是主语言中文，
    /// 与中文候选查学习语言的表分开，仍是「一个候选只显示一种辅助语言」。
    english_translator: Box<dyn Translator>,

    /// 用户词频，缺省为 [`NoLearner`]；私密输入期间只读不写（[`learning::MutedLearner`]）。
    learner: learning::MutedLearner,

    /// 当前拼音缓冲区。
    composition: Composition,

    /// 英文词表，中英混输用；没有就不出英文候选。
    english: Option<WordList>,

    /// 英文模式（壳里 Caps Lock 亮着）：缓冲区里的字母不当拼音，候选来自英文词表的补全与纠正。
    english_mode: bool,

    /// 全角标点与引号配对状态。
    punctuation: Punctuation,

    /// 中文标点转换开关。
    full_width_punctuation: bool,

    /// 中文标点开着也保持半角的符号（`[general] half_width_symbols`，#893）。
    half_width_symbols: Vec<char>,

    /// 成对符号开关：中文与日文模式一份、英文模式一份（见 [`Self::pair_punctuation`]）。
    pair_punctuation: (bool, bool),

    /// 用户定义的短语，按输入码精确匹配、按权重排在最前。
    custom_phrases: Vec<crate::CustomPhrase>,

    /// 屏蔽词：候选文本里含有其中任何一个就整条丢掉。自定义短语不过这一关。
    blocked: Vec<String>,

    /// 通讯录（壳读系统通讯录交来，用户在设置里开了才有）：名字并进查词，见 [`Self::set_contacts`]。
    contacts: Option<crate::ContactBook>,

    /// 中文模式下整段是英文词（或像英文词的开头）时给不给英文候选与补全（配置 `[general] english_in_chinese`，缺省开）。
    english_in_chinese: bool,

    /// 中英混输时中文候选总在英文词前面（缺省关：拼音不像话的输入英文词排第一，常在中文模式里打英文词的人靠它）。
    chinese_first: bool,

    /// 拼写纠错（整段一处编辑的纠正与整句里的敲错边，含个人敲错表）开不开，配置 `[general] spelling_correction`，缺省开。
    spelling_correction: bool,

    /// 中文模式下英文候选（精确词 + 补全）最多几个（配置 `[general] english_max_in_chinese`，缺省 4）。
    english_max_in_chinese: usize,

    /// 英文候选旁显示音标（配置 `[general] show_english_pronunciation`，缺省关）。
    /// 开着时把音标填进 `Candidate::reading`，平台层的 annotation 会画在候选词后面。
    show_english_pronunciation: bool,

    /// 英文音标表（随包 `english-ipa.qj`），键是小写词、值是 `/ˈkɑrɡoʊ/`。没有就一律不显示音标。
    english_pronunciations: Option<WordList>,

    /// 有中文候选时英文最高排到第几位（配置 `[general] english_min_position`，缺省 1 即不限制）。
    english_min_position: usize,

    /// 中西文混排自动补空格（配置 `[general] auto_space`，缺省关）。见 [`crate::spacing`]。
    auto_space: bool,

    /// 中文模式下 Shift+字母进组句缓冲区（配置 `[general] shift_letter = "compose"`，缺省关）。
    /// 关着由壳直接把大写字母交给应用，Core 这一路就不该收——否则 `Cpan` 这种会被当成拼音。
    shift_letter_compose: bool,

    /// 联想提供方，缺省为 [`NoPredictor`]。
    predictor: Box<dyn Predictor>,

    /// 显式选区翻译的独立提供方；未设置时沿用联想服务。
    translation_predictor: Option<Box<dyn Predictor>>,

    /// 整句转换的语言模型，缺省为 [`NoLanguageModel`]（退化成一元词频）。
    language_model: Box<dyn LanguageModel>,

    /// 整句路径的同步神经重打分器（字级 Transformer，查询里当场打分；CLI 评测用）。
    sentence_scorer: Option<Box<dyn SentenceScorer>>,

    /// 异步重打分：后台线程里的打分器，壳在停顿后送任务、轮询结果（见 [`rescoring`]）。
    rescorer: Option<rescoring::RescoreWorker>,

    /// 接的打分器是生成器（[`SentenceScorer::generates`]，含章·通变）：整句以生成为主、不重排词图路径。
    generative: bool,

    /// 「前文 + 整句文本 → 神经分」缓存，同步与异步打分共用。
    neural_cache: std::cell::RefCell<rescoring::NeuralCache>,

    /// 后台模型交结果时叫醒壳（[`Engine::set_rescoring_wake`]），两个后台线程共用。
    wake: rescoring::WakeSlot,

    /// 选词模型（试验）：候选窗前几条交给它重排一次，见 [`choice`]。
    choice: Option<choice::ChoiceRanker>,

    /// 选词模型比几条、看多长前文。
    choice_tier: choice::ChoiceTier,

    /// 壳给的应用里光标前的文本；`None` 时前文用本会话历史。
    rescoring_before: Option<String>,

    /// 重打分时神经得分的权重 λ：最终分 = 路径分 + λ·(神经分 − 静态分)。
    neural_weight: f64,

    /// 只有路径分与最优路径差距在这么多 nat 以内的路径才参与重排：差距大的多半是个人 n-gram 拉开的，通用模型不该翻盘。
    neural_margin: f64,

    /// 重打分给模型看的前文长度（本会话最近上屏的字符数），0 为不给前文。
    neural_context: usize,

    /// 个人 n-gram 与静态模型插值的参数；只有回放调参会改（`set_interpolation`），壳用缺省值。
    interpolation: Interpolation,

    /// 整句转换的搜索规模；同上，只有回放调参会改（`set_search_limits`）。见 [`sentence::SearchLimits`]。
    search_limits: sentence::SearchLimits,

    /// 敲错纠正的代价；同上，只有回放调参会改（`set_typo_costs`）。
    typo_costs: TypoCosts,

    /// 最近几次上屏各记了哪些学习、之后退格了几个字；用户把它们删掉重选时把学习退回去（见 [`Self::note_backspace`]）。
    /// 最新的在末尾，最多留 [`RECENT_COMMITS`] 条。
    recent_commits: Vec<LastCommit>,

    /// 本次 commit 里记下的词转移，commit 结束时搬进 `last_commit`。
    recording: Vec<Transition>,

    /// 输入日志的落盘方；缺省不记，私密输入期间一律不记（[`input_log::MutedLogger`]）。
    logger: input_log::MutedLogger,

    /// 私密输入中（见 [`Self::set_private`]）：不学、不记、不发云端。
    private: bool,

    /// 输入日志条目的序号。
    log_sequence: u64,

    /// 最近一次查询的候选顺序是否经过神经重排（`rescore_paths` 置位，`query` 开头清零），写进输入日志。
    last_rescored: std::cell::Cell<bool>,

    /// 最近一次查询里选词模型排过这页的记录（`rerank_choices` 写，`query` 开头清零），写进输入日志。
    last_choice: std::cell::Cell<Option<input_log::ChoiceNote>>,

    /// 最近一次查询里选词模型给各候选的分（`rerank_choices` 写，`query` 开头清空），给评测看。
    last_choice_scores: std::cell::RefCell<Vec<choice::ChoiceScore>>,

    /// 这次查询里敲错边读出、当备选插进来的整句（[`Engine::plain_sentence`]）：选词重排不拿它们比。
    corrected_alternates: std::cell::RefCell<Vec<String>>,

    /// 这段组句里第一次退格前的缓冲区：上屏时与最终键串不同就记一条 `retype`。
    retype_snapshot: Option<String>,

    /// 前面选好、还没交给应用的词（见 `held` 模块）。
    held: Vec<held::HeldSelection>,

    /// 选词后剩下拼音时先不上屏（[`Self::set_hold_selections`]，缺省开）。
    hold_selections: bool,

    /// 组句外直通给应用的字符，攒到下一次上屏或上文断开时写成一条 `passthrough`。
    passthrough_pending: String,

    /// 这段组句翻了几页候选。
    page_turns: u32,

    /// 这段组句第一键的时刻（算首键到上屏的毫秒）。
    composition_started: Option<Instant>,

    /// 上一记退格是不是正好把组句删空了：下一记如果是自动重复就吞掉，
    /// 别让它接着删应用里已经上屏的字。
    backspace_emptied: bool,

    /// 紧跟着的这一次 `commit` 是「只上屏第几个字」挑出来的（见 [`Self::pick_char`]）。
    /// 挑字是用户明确的意图声明：上屏的那个字要算选过一次，整段拼音选完时合成词也算数，
    /// 但**不从原候选继承译词**——用户没选那个词，不该顺带记它的词汇。
    picked_char: bool,

    /// 这一笔挑的那个字的**自己的**音节（「交易中心」挑「易」是 `yi`）：学习按它记，
    /// 不吃整段前缀。吃掉多少拼音另按候选带的前缀算，见 `Engine::pick_char`。
    picked_syllable: Option<String>,

    /// 输入统计用的键数与打字时长。
    typing: statistics::Typing,

    /// 正在输入的应用标识，壳在焦点变化时给；写进输入日志。
    application: Option<String>,

    /// 上次记 `break` 之后有没有上屏过：没有就不再记，免得失焦一次记一条。
    committed_since_break: bool,

    /// 输入统计的累计方（打了多少字）；缺省不记。
    meter: Box<dyn UsageMeter>,

    /// 上屏记不记进输入统计（见 [`Self::set_metered`]）；壳的工具框（快捷翻译的原文、常用语编辑）里关掉。
    metered: bool,

    /// 学习语言的词汇记录（见过 / 上屏过哪些译词）；缺省不记也不标生词。
    vocabulary: Box<dyn VocabularyTracker>,

    /// 释义兜底：释义表里没有的词上屏后问云端；缺省不问。
    gloss_filler: Box<dyn GlossFiller>,

    /// 候选窗口当前页上的译词（壳每次画完告知），上屏时记成「看到过」。
    displayed: Vec<(Language, String)>,

    /// 上屏过带译词的词、等那句话写完当例句。
    examples: vocabulary::ExampleCollector,

    /// 上一次查询的摘要，上屏时写进输入日志。
    last_query: std::cell::RefCell<Option<query::QuerySnapshot>>,

    /// 这段组句生成过的 UUID / 时间戳：(关键字, 各写法)。壳每次刷新都重查候选，同一段组句里得是同一组值；新一段组句的第一键清掉。
    generated_forms: std::cell::RefCell<Option<(String, Vec<String>)>>,

    /// 上一次算过的拼写纠正：(作用域, 结果)。query 算一次，commit / take_raw 复用，别再跑一遍变体枚举。
    correction_cache: std::cell::RefCell<Option<(String, Option<Correction>)>>,

    /// 整句转换的格子候选缓存：跨按键复用，学习数据一变就清（见 [`Self::forget_span_cache`]）。
    span_cache: std::cell::RefCell<sentence::SpanCache>,

    /// 短语级语言模型（知意的三元 n-gram）：选词重排里给整段候选打 ln P，没接时用二元模型逐词累加。
    phrase_model: Option<std::sync::Arc<dyn sentence::PhraseModel>>,

    /// 本次会话经我们上屏的文本，按应用分开记；应用不给光标前文时给模型当前文。
    history: InputHistory,

    /// 最近一次联想请求的序号，0 表示还没发过。
    prediction_sequence: u64,

    /// 尚未返回的请求。组句联想与整句候选翻译可同时在飞，不能只记最后一条。
    pending_predictions: HashMap<u64, prediction::PendingPrediction>,

    /// 连续上屏的链，个人 n-gram 与自动造词靠它。
    chain: CommitChain,
    /// 是否学习连续上屏的五笔新词；不控制拼音、双拼学习或已有词的词频。
    auto_phrase: bool,
    /// 五笔连续组词窗口最多容纳的汉字数，范围为 2～10。
    auto_phrase_max_chars: usize,

    /// 模糊音开关，缺省全关。
    fuzzy: FuzzyRules,

    /// 双拼方案，`None` 为全拼。开着时缓冲区里是双拼键，查词前先解成全拼（见 [`crate::shuangpin`]）。
    shuangpin: Option<Arc<Layout>>,

    /// 双拼方案下 preedit 显示原始按键（如 `ljse`）还是展开成全拼（`lan'se`）。
    shuangpin_raw_preedit: bool,

    /// 双拼方案下候选窗口的拼音行显示原始按键还是全拼，与 [`Self::shuangpin_raw_preedit`] 各管各的。
    shuangpin_raw_window: bool,

    /// 双拼方案下同时接受全拼（以及同一输入里两种打法的混用），见 [`crate::shuangpin`] 的混输一节。
    shuangpin_full_pinyin: bool,

    /// 注音模式开关，開著時緩衝區裡是注音大千鍵位，查詞前先解成拼音（見 [`crate::zhuyin`]）。
    zhuyin: bool,

    /// 九宫格 / 十四键方案：缓冲区里是键码（可混着已选定的字母），见 [`crate::nine_key`]。
    nine_key: bool,

    /// 开着 `nine_key` 时是哪种键盘。
    keypad: Keypad,

    /// 九宫格要保住的读法：(当时的缓冲区, 各音节在缓冲区里的起点与写法)。退格把选定的音节退回成数字、
    /// 点拼音行把光标挪进中间时记下；之后只删键或挪光标时候选与拼音行仍按这些写法排
    /// （`ni` 退回成 `64` 还读 ni，不换成默认的 mi），见 `unpin_nine_key`、`keep_nine_key_reading`。
    nine_key_unpinned: Option<(String, Vec<(usize, String)>)>,

    /// 形码方案（五笔或用户导入的）。`Some` 时编码参与查询，按前缀查表（见 [`Engine::query_code`]）。
    code: Option<CodeScheme>,

    /// 拼音侧（全拼 / 双拼 / 注音）参不参与查询，缺省参与。
    ///
    /// 与 `code` 组合出三种情形：只有拼音（形码关）、只有形码（拼音关，`[general] scheme = "none"`）、
    /// **两边都开 = 混输**（编码打全的形码候选在前，见 [`Engine::query_mixed`]）。两个都关着时按拼音走。
    phonetic: bool,

    /// emoji 表，没有就不出 emoji 候选。
    emoji: Option<EmojiTable>,

    /// 每次查询最多插几个 emoji（配置 `[general] emoji`，缺省 3）；0 不出 emoji，表照样加载。
    emoji_limit: usize,

    /// 内置的颜文字表，带上 emoji 表时一起启用。
    kaomoji: Option<&'static EmojiTable>,

    /// 每次查询最多插几个颜文字（配置 `[general] kaomoji`，缺省 1）。
    kaomoji_limit: usize,

    /// 内置的符号表，带上 emoji 表时一起启用。
    symbols: Option<&'static EmojiTable>,

    /// 每次查询最多插几个符号（配置 `[general] symbols`，缺省 1）。
    symbol_limit: usize,

    /// 打开着的符号面板；`None` 是没开。上屏与清空时关掉。
    panel: Option<SymbolPanel>,

    /// 面板条目的使用记录：打开面板时排「常用」，从面板上屏时记一次；缺省不记。
    panel_history: Box<dyn PanelHistory>,

    /// 面板上次关掉时停在哪组：没在组句时打开就回到那组。
    panel_group: Option<PanelGroup>,

    /// 翻译组上次选的目标语言；没选过跟学习语言走。
    panel_language: Option<Language>,

    /// 翻译组的译文缓存，换联想提供方时清空。
    panel_translations: TranslationCache,

    /// 辅码态：`None` 是拼音态，`Some` 是辅码态（空串 = 刚敲下触发键、码段还没开始）。
    /// 码段不进 `composition`：它与拼音分段记账、分段画（见 [`AuxSegment`]）。
    aux_code: Option<String>,

    /// 辅码总开关（配置项 `[aux_code] enabled`，缺省关）：关着时触发键不进辅码态、纯拼音态也不挂码。
    aux_enabled: bool,

    /// 候选上是否显示码（配置项 `[general] aux_code_show`，缺省关）：纯拼音态逐候查首条码的短路开关，
    /// 由壳装配时告知（辅码态不受它管，看码有引导意义）。
    aux_show: bool,

    /// 拼音行按高亮候选显示带调拼音（配置项 `[general] show_tones`，缺省关），见 [`Self::toned_syllables`]。
    show_tones: bool,

    /// 进辅码态的触发键，配置项 `[general] aux_code_key`，缺省 [`DEFAULT_AUX_CODE_KEY`]。
    aux_code_key: char,

    /// 码段删空后是否留在辅码态（配置项 `[general] aux_code_keep_empty`，缺省开）：开 = 删空停在
    /// 辅码态（`;` 仍在、候选全回），空码段再按一次退格才退出；关 = 删空即回拼音态。
    aux_keep_empty: bool,

    /// 辅码码表，壳按用户目录 `codes/` 与配置装配；空表示没装码表（辅码态筛不出任何词）。
    aux_codes: Vec<Arc<dyn AuxCodeLookup>>,

    /// 繁体输出：候选出 Core 时换成繁体、上屏时换回简体，缺省不转（见 [`crate::traditional`]）。
    traditional: Traditional,
}

/// 英文补全最多几条（`compa` → company / compare / …）。
const ENGLISH_COMPLETIONS: usize = 3;

/// 中文模式下英文候选的缺省上限：1 条精确词 + 3 条补全，与以前的行为一致。
pub const ENGLISH_CANDIDATES_MAX: usize = ENGLISH_COMPLETIONS + 1;

/// 原样上屏的字母串至少几个字母才当英文词学：单字母（`a`、`I`）不值得记。
const MIN_ENGLISH_WORD_LETTERS: usize = 2;

/// 原样上屏的字母串最多几个字母才当英文词学：再长的多半不是一个词，是一整句打不出来的输入
/// （`yongdockerbushuhenfangbian`），学进去会反过来堵住混输那条路。
/// 15 是 2026-09-25 按数据定的：用户个人表 1102 条里超过 15 个字母的 9 条全是失败的拼音、无一真词；
/// 随包英文词表 94568 条里超过 15 个字母的只占 0.69%，而那些词基本都已经在随包表里、不靠学。
/// 英文模式下不设这个上限：那时敲的本来就是英文。
const MAX_ENGLISH_WORD_LETTERS: usize = 15;

/// 英文模式一次最多给几条候选：两页足够，再往后没人翻。
const ENGLISH_MODE_CANDIDATES: usize = 18;

/// 英文补全至少要几个字母：太短的前缀谁都像。
const MIN_COMPLETION_LETTERS: usize = 3;

/// 中文模式下随包英文词表补全的最低词频（Zipf × 1000，对应 Zipf 3.0 即百万分之一）：
/// 滤掉 `WSMan` / `Shijiazhuang` / `Wodehouse` / `danseuse` 这类冷门专名与生僻词对简拼和半打拼音的干扰；
/// 个人英文词表（用户用过的词）不受此门槛限制。
const MIN_COMPLETION_FREQUENCY: u32 = 3000;

/// 整段末尾当英文词的尾段至少几个字母，前面的拼音头至少几个字母（见 `query::EnglishTail`）。
const MIN_ENGLISH_TAIL_LETTERS: usize = 2;
const MIN_ENGLISH_TAIL_HEAD_LETTERS: usize = 2;

/// 尾段自己也是合法拼音时（`fan`、`database`）至少几个字母才考虑英文读法：三个字母的拼音音节太多。
const MIN_PINYIN_LIKE_TAIL_LETTERS: usize = 4;

/// 句中切到英文的代价（log 概率）：尾段像拼音时英文读法要比拼音读法高出这么多才胜出。拍的，攒够日志后用 `--replay` 调。
const ENGLISH_SWITCH_PENALTY: f64 = 3.0;

/// 英文词频的下限（Zipf）：没有词频的词按百万分之一算。
const ENGLISH_ZIPF_FLOOR: f64 = 3.0;

/// emoji、颜文字、符号只配给前几个候选，每个词最多几个、每样一次最多几个。
/// 颜文字宽，一个词只跟一个，免得把横排撑长。
const EMOJI_SCAN: usize = 5;
const EMOJI_PER_WORD: usize = 2;
const KAOMOJI_PER_WORD: usize = 1;
const EMOJI_TOTAL: usize = 3;

/// 「日期 / 时间 / 星期」这几个词排在前几条里才跟快捷写法（同 emoji 配词的范围；九宫格 7474 的日期常排第四）：再往后多半是长输入的前缀词。
const KEYWORD_SCAN: usize = 5;

/// 快捷写法最多几条紧跟第一个词（sj 的十五条全插在前面，会把简拼原来第一页的
/// 词——世纪、时间——整片推到后面去）。其余垫到候选末尾。
const INLINE_SHORTCUTS: usize = 3;

/// 自动造词：用户连着选出的两个词，合起来不在词库里、且这条接续已记过这么多次，就记成用户词。
/// 同一段拼音里连着选出来的（`qingjian` 选 青 再选 简）是「用户把它当一个词打」的强信号，一次就造：
/// 下次整段与简拼都排在前面，不用逐字再选；选错造出的词只在敲同样的音时出现，可以删掉。
const AUTO_WORD_THRESHOLD_SAME_BUFFER: u32 = 1;

/// 分两段打的（`qing` 选 青、再打 `jian` 选 简）信号弱一些，要三次，免得 了我 这类虚词接续也成词。
const AUTO_WORD_THRESHOLD: u32 = 3;

/// 退格撤销最多回看几次上屏：删掉「沃德 书」两个词再重打时，要能找到两个词之前的那一次。
const RECENT_COMMITS: usize = 4;

/// 全拼选过的词按简拼另记一份选择时键的前缀（`^ss`）：与真在那串键下的选择分开，排序时排在它们后面，
/// 中英文谁在前也不看它。真的键只有小写字母，不会撞上。
const ABBREVIATION_CHOICE_PREFIX: char = '^';

/// 前后两个词自动合成的词最多几个字：再长就不是词而是短语了。
const AUTO_WORD_MAX_CHARS: usize = 4;

/// 一次选中的整句（几个多字词拼成，交易 + 中心）记成用户词的最多几个字：一次接受的长句多半是模型给的首选，
/// 下次一字不差再打的机会也小（分几次选完的见 [`BUFFER_PHRASE_MAX_CHARS`]）。冻结回放里 4 字与 6 字逐条相同，取宽的。
const SENTENCE_WORD_MAX_CHARS: usize = 6;

/// 一段拼音分几次选完、合起来记成用户词的最多几个字（整句记忆）：用户逐字纠正过的整句，下次同样的全拼或简拼直接出。
/// 再长的多半是一大段话，下次一字不差再打一遍的机会很小。
const BUFFER_PHRASE_MAX_CHARS: usize = 20;

/// 用户自己点选的词，转移记几份；整句路径里顺带的记一份。
/// 整句是模型自己算出来的，按空格接受它会把这条路径喂回模型，形成自我强化；用户明确改选的词要能压过这种回声。
pub const EXPLICIT_TRANSITION_WEIGHT: u32 = 2;

/// 拼音短于这个字母数不联想：一两个字母的意图太模糊，白花一次请求。
const MIN_PREDICTION_LETTERS: usize = 2;

/// 辅码触发键的缺省值（`[general] aux_code_key`）。
pub const DEFAULT_AUX_CODE_KEY: char = ';';

/// 随联想请求附带的本地候选条数。
const PREDICTION_CANDIDATE_HINTS: usize = 5;

/// 一次查询最多给壳多少条候选。同音字最多的音节也不到这个数，再往后都是长词，没人会翻到。
const MAX_CANDIDATES: usize = 500;

/// 神经重打分看 Viterbi 的前几条路径：束宽是 8，再多也没有。
const RESCORE_PATHS: usize = 6;

/// 长输入最多给几条整句候选（重排后的前几条路径）：一条不够用，长句错一个字就得拆开重打。
const SENTENCE_CANDIDATES: usize = 3;

/// 接了选词模型时长输入给几条整句候选：词图交出前这么多条不同的整句，由选词模型带上文整句重排，
/// 重排后只显示前 [`SENTENCE_CANDIDATES`] 条（`trim_sentence_alternates`）。
const CHOICE_SENTENCE_CANDIDATES: usize = 16;

/// 结构上打平的切分（`shang ou` / `shan gou`）最多比几种，见 [`Engine::sentence_segmentation`]。
const TIED_SEGMENTATIONS: usize = 3;

/// 短于这么多音节的不给备选整句：那时候选表里的词级候选比另一种读法有用。
const ALTERNATE_MIN_SYLLABLES: usize = 4;

/// 短于这么多字母的不让模型直接生成整句：那么短的输入词级候选够用，生成的几十毫秒不值。
const MIN_GENERATED_LETTERS: usize = 6;

/// 接了生成器时，拼音干净且至少这么多音节，生成的整句才排在词图前面；更短的词图在前（带着个人习惯），生成的排第二。
/// 短输入上生成器不懂个人习惯，会盖掉用户常打的词；门槛怎么定的见 `docs/notes/crate-notes.md`（qingjian-core「生成器」）。
const GENERATED_LEAD_MIN_SYLLABLES: usize = 6;

/// 神经重打分的缺省权重 λ（见 `Engine::neural_weight`）：整句评测集上 0.5 到 1.0 一样好、0.75 最高（见 docs/notes/neural-rescoring.md），
/// 取 0.5 给个人 n-gram 留余量；回放里看到的「λ 大整句掉」是那把尺子的偏差。
pub const NEURAL_WEIGHT: f64 = 0.5;

/// 神经重打分的缺省门槛（nat）：路径分落后最优路径超过这么多的不参与重排。缺省不设（4 nat 试过没帮助），留作调参的旋钮。
pub const NEURAL_MARGIN: f64 = f64::INFINITY;

/// 重打分给模型看的前文：本次会话最近上屏的这么多个字符。
pub const RESCORE_CONTEXT_CHARS: usize = 64;

impl Engine {
    /// 零声母简写开关（`[general] zero_initial_abbreviation`，缺省关）。
    ///
    /// 关着时切分与不带这个功能完全一致；打开后 `aquan` 才出「安全」、`e'liao` 才出「饵料」。
    pub fn set_zero_initial_abbreviation(&mut self, on: bool) {
        crate::parser::set_zero_initial_abbreviation(on);
    }

    pub fn new(dictionary: Dictionary) -> Self {
        Self {
            dictionary,
            u_stroke_hint: true,
            extra_dictionaries: Vec::new(),
            model_words: None,
            companion_words: None,
            translator: Box::new(NoTranslator),
            english_translator: Box::new(NoTranslator),
            modes: ModeKeys::default(),
            aux_weighting: false,
            calendar_group_first: false,
            learner: learning::MutedLearner::new(Box::new(NoLearner)),
            composition: Composition::default(),
            english: None,
            english_mode: false,
            punctuation: Punctuation::default(),
            full_width_punctuation: true,
            half_width_symbols: Vec::new(),
            pair_punctuation: (true, false),
            custom_phrases: Vec::new(),
            blocked: Vec::new(),
            contacts: None,
            english_in_chinese: true,
            chinese_first: false,
            spelling_correction: true,
            english_max_in_chinese: ENGLISH_CANDIDATES_MAX,
            english_min_position: 1,
            show_english_pronunciation: false,
            english_pronunciations: None,
            auto_space: false,
            shift_letter_compose: false,
            predictor: Box::new(NoPredictor),
            translation_predictor: None,
            language_model: Box::new(NoLanguageModel),
            sentence_scorer: None,
            rescorer: None,
            generative: false,
            wake: rescoring::WakeSlot::default(),
            neural_cache: std::cell::RefCell::new(rescoring::NeuralCache::default()),
            choice: None,
            choice_tier: choice::ChoiceTier::default(),
            rescoring_before: None,
            neural_weight: NEURAL_WEIGHT,
            neural_margin: NEURAL_MARGIN,
            interpolation: Interpolation::DEFAULT,
            typo_costs: TypoCosts::DEFAULT,
            search_limits: sentence::SearchLimits::DEFAULT,
            neural_context: RESCORE_CONTEXT_CHARS,
            correction_cache: std::cell::RefCell::new(None),
            span_cache: std::cell::RefCell::new(sentence::SpanCache::default()),
            phrase_model: None,
            recent_commits: Vec::new(),
            logger: input_log::MutedLogger::new(Box::new(NoInputLogger)),
            private: false,
            log_sequence: 0,
            last_rescored: std::cell::Cell::new(false),
            last_choice: std::cell::Cell::new(None),
            last_choice_scores: std::cell::RefCell::default(),
            corrected_alternates: std::cell::RefCell::default(),
            retype_snapshot: None,
            held: Vec::new(),
            hold_selections: true,
            passthrough_pending: String::new(),
            page_turns: 0,
            composition_started: None,
            backspace_emptied: false,
            picked_char: false,
            picked_syllable: None,
            typing: statistics::Typing::default(),
            application: None,
            committed_since_break: false,
            meter: Box::new(NoUsageMeter),
            metered: true,
            vocabulary: Box::new(NoVocabularyTracker),
            gloss_filler: Box::new(NoGlossFiller),
            displayed: Vec::new(),
            examples: vocabulary::ExampleCollector::default(),
            last_query: std::cell::RefCell::new(None),
            generated_forms: std::cell::RefCell::new(None),
            recording: Vec::new(),
            history: InputHistory::default(),
            prediction_sequence: 0,
            pending_predictions: HashMap::new(),
            chain: CommitChain::default(),
            auto_phrase: true,
            auto_phrase_max_chars: 4,
            fuzzy: FuzzyRules::default(),
            shuangpin: None,
            shuangpin_raw_preedit: false,
            shuangpin_raw_window: false,
            shuangpin_full_pinyin: false,
            zhuyin: false,
            nine_key: false,
            keypad: Keypad::Nine,
            nine_key_unpinned: None,
            code: None,
            phonetic: true,
            emoji: None,
            emoji_limit: EMOJI_TOTAL,
            kaomoji: None,
            kaomoji_limit: 1,
            symbols: None,
            symbol_limit: 1,
            panel: None,
            panel_history: Box::new(NoPanelHistory),
            panel_group: None,
            panel_language: None,
            panel_translations: TranslationCache::default(),
            aux_code: None,
            aux_enabled: false,
            aux_show: false,
            show_tones: false,
            aux_code_key: DEFAULT_AUX_CODE_KEY,
            aux_keep_empty: true,
            aux_codes: Vec::new(),
            traditional: Traditional::default(),
        }
    }
}

/// 缓冲区是否是英文直输段：含拼音键与 `'` 以外的字符（`no-way`、`a.b`），且不是表达式 / 问字模式。
/// 微软 / 搜狗双拼下 `;` 也是拼音键。
fn is_raw(text: &str, modes: ModeKeys, shuangpin: Option<&Layout>, zhuyin: bool) -> bool {
    let is_key = |c: char| {
        if zhuyin {
            crate::zhuyin::layout::map_key(c).is_some() || c == ' '
        } else {
            match shuangpin {
                Some(scheme) => scheme.is_key(c),
                None => c.is_ascii_lowercase(),
            }
        }
    };
    !text.is_empty()
        && !modes.is_expression(text, zhuyin)
        && !modes.is_question(text, zhuyin)
        && text.chars().any(|c| !(is_key(c) || c == '\''))
}

/// 命中是否靠模糊音：某个音节不被敲的那个模式接受。
/// 原样上屏的字母串像不像一个英文词：纯 ASCII 字母、至少两个。中文模式下还要求它**不能**切成完整的拼音
/// （`hao` 回车多半是要拼音字母本身，`gist` / `python` / `hello` 切不干净才是英文），
/// 且不能长过 [`MAX_ENGLISH_WORD_LETTERS`]；英文模式下敲的全是英文，两条都不用判。
fn looks_like_english_word(raw: &str, english_mode: bool) -> bool {
    if raw.len() < MIN_ENGLISH_WORD_LETTERS || !raw.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    english_mode
        || (raw.len() <= MAX_ENGLISH_WORD_LETTERS
            && !parser::is_fully_segmentable(&raw.to_ascii_lowercase()))
}

/// 模式的记忆化键：完整音节原样，前缀音节后加 `*`。
fn pattern_key(pattern: &[qingjian_dictionary::SyllablePattern<'_>]) -> String {
    let mut key = String::with_capacity(pattern.len() * 7);
    for p in pattern {
        key.push_str(p.text);
        if !p.complete {
            key.push('*');
        }
        key.push(' ');
    }
    key
}

/// 末尾 `count` 个字符。
fn take_last_chars(text: &str, count: usize) -> String {
    let total = text.chars().count();
    text.chars().skip(total.saturating_sub(count)).collect()
}

/// 开头 `count` 个字符。
fn take_first_chars(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// 光标后剩余拼音的显示形式：能切就按音节用 `'` 连上，切不动就原样。
fn marked_rest(rest: &str) -> String {
    if rest.is_empty() {
        return String::new();
    }
    match segment_longest_prefix(rest) {
        Ok((segmentations, tail)) => query::join_spelled(&segmentations, tail),
        Err(_) => rest.to_owned(),
    }
}

impl Engine {
    /// 按当前模糊音规则切分。模糊音只扩展切分候选，不改用户敲的字母；
    /// 后续查词仍由 [`FuzzyRules::expand`] 负责给模糊写法计价。
    fn fuzzy_segment(&self, text: &str) -> Result<Vec<Segmentation>, ParseError> {
        if !self.fuzzy.any() {
            return parser::segment(text);
        }
        parser::segment_with(text, |candidate| {
            self.fuzzy
                .readings(candidate)
                .iter()
                .any(|reading| parser::is_syllable(reading))
        })
    }

    /// 整段切不动时退而求其次：找能切分的最长前缀，剩余字母作为尾部返回。
    /// 模糊音开启时，前缀也允许按模糊写法成为完整音节（`zuang` → `zhuang`）。
    fn segment_longest_prefix<'a>(
        &self,
        text: &'a str,
    ) -> Result<(Vec<Segmentation>, &'a str), ParseError> {
        match self.fuzzy_segment(text) {
            Ok(segmentations) => Ok((segmentations, "")),
            Err(ParseError::NoSegmentation) => (1..text.len())
                .rev()
                .find_map(|end| {
                    self.fuzzy_segment(&text[..end])
                        .ok()
                        .map(|s| (s, &text[end..]))
                })
                .ok_or(ParseError::NoSegmentation),
            Err(error) => Err(error),
        }
    }
}

/// 整段切不动时退而求其次：找能切分的最长前缀，剩余字母作为尾部返回。
/// `kaifv` → (`kai f…` 的切分, `v`)。连第一个字母都切不动才报错。
fn segment_longest_prefix(text: &str) -> Result<(Vec<Segmentation>, &str), ParseError> {
    match parser::segment(text) {
        Ok(segmentations) => Ok((segmentations, "")),
        Err(ParseError::NoSegmentation) => (1..text.len())
            .rev()
            .find_map(|end| {
                parser::segment(&text[..end])
                    .ok()
                    .map(|s| (s, &text[end..]))
            })
            .ok_or(ParseError::NoSegmentation),
        Err(error) => Err(error),
    }
}

/// 候选的音节序列在 `input` 开头覆盖了多少个字节。音节之间允许有 `'`。
///
/// 每个音节吃掉输入里与它相同的最长前缀：全拼 `kaifa` 的 开发 吃 5 个，简拼 `kf` 的 开发 吃 2 个，
/// 未打完的 `kaif` 也吃完。吃不到任何字母说明候选与输入的切分方式不一致，就此停止。
/// 按输入串记选择用的键：作用域开头 `len` 个字节里的字母（去掉分隔符 `'`），
/// 查询时按候选覆盖的字母数截取同一个串，两边才对得上。
fn choice_key(scope: &str, len: usize) -> String {
    scope[..len.min(scope.len())]
        .chars()
        .filter(|c| *c != '\'')
        .collect()
}

/// 切分里非末尾的简拼音节数，见 `ranking::Scored::abbreviated`。
/// 这种切分每个音节都完整：敲的拼音照原样就读得通。这时首选只按原样读，拼写纠错的读法只当备选。
fn reads_as_typed(segmentation: &Segmentation) -> bool {
    segmentation.incomplete_count() == 0
}

fn abbreviated_count(patterns: &[qingjian_dictionary::SyllablePattern<'_>]) -> usize {
    patterns
        .iter()
        .rev()
        .skip(1)
        .filter(|p| !p.complete)
        .count()
}

/// 候选读音的学习键：音节无分隔符连起来（`kai fa` → `kaifa`）。
/// 按输入串记选择时与字面键各记一份，换个打法也认账（见 [`Learner::record_choice`]）。
fn reading_key<'a>(syllables: impl IntoIterator<Item = &'a str>) -> String {
    syllables.into_iter().collect()
}

#[cfg(test)]
mod tests;
