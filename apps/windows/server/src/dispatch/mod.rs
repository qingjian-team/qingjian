//! 协议分派：把 DLL 发来的 [`ClientMessage`] 交给 Engine，产出回给 DLL 的 [`ServerMessage`]。
//! 消息分派在 `message`，会话在 `session`，组句展示状态在 `composed`，按键在 `key`，
//! 候选窗口输出在 `candidates`，状态条在 `status`，翻译选中文字在 `translate`，配置热加载在 `reload`，
//! 本地整句模型在 `rescore`，形码码表在 `code`，符号面板在 `panel`。

mod candidates;
pub mod clipboard_source;
mod composed;
mod config;
mod key;
mod key_hint;
mod message;
mod mode;
mod panel;
mod reload;
mod rescore;
mod schemes;
mod session;
mod status;
mod trace;
mod translate;

use std::collections::HashMap;
use std::path::PathBuf;

use qingjian_core::candidate::arrows::Focus;
use qingjian_core::{Engine, Grid, TelexComposer};
use qingjian_platform::logs::CompositionTrace;
use qingjian_platform::protocol::{
    CaretEdit, ClientMessage, Frame, IndicatorState, InputSettings, ScreenRect, ServerMessage,
    SessionId,
};
use qingjian_platform::{LocalModelConfig, LogLevel, SchemeSlot};
use qingjian_render::Mode;

pub use self::candidates::{
    CandidateMenu, CandidateMouse, CandidateSink, FontSizes, NoopSink, RenderSettings,
};
use self::composed::Composed;
pub use self::config::RouterConfig;
use self::key_hint::KeyHintState;
pub use self::key_hint::{KeyHintContent, KeyHintView};
use self::panel::PanelGrid;
pub use self::panel::{PanelCell, PanelFrame, PanelMouse};
use self::reload::ConfigReload;
pub use self::reload::{DataDirs, attach_cloud};
pub use self::rescore::{ModelDirs, find_model};
use self::rescore::{ModelLoader, RescoreState};
pub use self::schemes::find_bundled_schemes;
use self::session::SessionInfo;
pub use self::status::{IndicatorMenu, NoopStatusSink, StatusEvent, StatusSink, StatusView};
use self::translate::Translation;

/// 同一时刻只有一个应用有键盘焦点，所以一个 Engine 持当前组句；焦点切到别的会话时先清掉上一个的残留。
pub struct Router {
    /// 输入内核，进程内唯一。
    engine: Engine,

    /// 每页候选数 / 云端槽位 / 排布 / 外观 / 翻页键等。
    config: RouterConfig,

    /// 活跃会话及各自的宿主应用。
    sessions: HashMap<SessionId, SessionInfo>,

    /// 当前持有组句的会话。
    focused: Option<SessionId>,

    /// 当前组句的展示状态；没在组句时为 `None`。
    composed: Option<Composed>,

    /// 「翻译选中文字」进行态；与 `composed` 互斥。
    translation: Option<Translation>,

    /// 已发出、等 DLL 回选区的请求号；对不上的 `Selection` 丢弃。
    pending_selection: Option<u64>,

    /// 鼠标点候选窗口上屏、还没交给 DLL 的文本（哪个会话的）：下一拍轮询或下一个键带走。
    clicked: Option<(SessionId, String)>,

    /// 「翻译选中文字」请求号计数器。
    selection_seq: u64,

    /// 这一键要 DLL 对文档做的成对符号编辑（#928），随这次 `KeyResult` 带走。
    pending_caret: Option<CaretEdit>,

    /// 整句补全（preedit 右侧、Tab 上屏）；缓冲变化时清空。
    sentence: Option<String>,

    /// 相邻换位纠错提示对应的扩展词库唯一词；显示期间由专用组合键上屏。
    transpose_hint: Option<qingjian_core::TransposeMatch>,

    /// 用户已用导航、移动光标等操作收起当前提示：同一段组句内不再恢复，重新输入才清掉。
    transpose_hint_dismissed: bool,

    /// 删候选后的屏幕提示，随下一帧下发、下一次按键清。
    notice: Option<String>,

    /// 用户从菜单发起、正在等待的模型译文生成；第三项是独立输入法指定的目标语言，中文候选为 `None`。
    candidate_translation: Option<(
        u64,
        qingjian_core::Candidate,
        Option<qingjian_core::Language>,
    )>,

    /// 当前高亮候选在布局里的下标（跨页）。
    highlight: usize,

    /// 横排展开成矩阵时的视口；`None` 是单行。新一轮查询收回单行（与 macOS 壳的 `Session` 一致）。
    grid: Option<Grid>,

    /// 方向键归拼音行还是候选（`arrows::route`）。改拼音时每敲一键都重查，所以跨查询保留，缓冲清空才回到候选。
    focus: Focus,

    /// 这轮查询里动过高亮：动过就不再拿重排结果换掉候选；注音模式数字键动过之后才选词。
    navigated: bool,

    /// 配置热加载状态；`None` 表示不热加载。
    reload: Option<ConfigReload>,

    /// 候选窗口输出端；Windows 上由 [`crate::ui`] 注入。
    candidates: Box<dyn CandidateSink>,

    /// 悬浮状态条输出端；Windows 上由 [`crate::ui`] 注入。
    status: Box<dyn StatusSink>,

    /// 当前中英模式（`true` 英文）；按应用记忆时是 `mode_session` 对应的那份。
    english: bool,

    /// 当前是否为越南语第三输入法。
    vietnamese_mode: bool,

    /// 越南语 Simple Telex 当前词。
    vietnamese: TelexComposer,

    /// 越南语输入候选词表。
    vietnamese_words: Option<qingjian_dictionary::WordList>,

    /// 越南语候选的中文释义：个人模型译词优先，随包反向词库兜底。
    vietnamese_glossary: Option<qingjian_translate::LayeredTranslator>,

    /// 最近同步中英状态的会话，与持有组句的 `focused` 分开，切模式不抢走待上屏的组句。
    mode_session: Option<SessionId>,

    /// 应用 exe 名（小写）到中英状态；会话断开仍保留，Server 重启后清空。
    app_modes: HashMap<String, (bool, bool)>,

    /// 当前输入法是不是青简：有 DLL 来取模式就是，切成别的输入法或前台切到无青简窗口后收起。状态条只在这时显示。
    ime_active: bool,

    /// 来自前台青简 DLL 的活跃消息单调序号（`SyncMode` / `ModeChanged` / `Key` / `Poll` / `Selection`）；
    /// 与 UI 线程共享，用来在切窗宽限期后无竞态地确认新前台是否还在用青简。
    ime_activity_seq: u64,

    /// 聚焦会话最近报来的光标矩形；云联想异步到达时按它原地重摆候选窗口。
    last_rect: Option<ScreenRect>,

    /// 上次真正显示的帧与位置：没变就不重画（组字期间的空转 Poll 很多）。
    last_shown: Option<(Frame, Mode, ScreenRect, Option<KeyHintView>)>,

    /// 符号面板当前分类的格子；面板没开时为 `None`。
    panel: Option<PanelGrid>,

    /// 上次显示的面板与光标矩形，没变就不重画；面板没在显示时为 `None`。
    last_panel: Option<(PanelFrame, Option<ScreenRect>)>,

    /// 去哪找本地模型。
    model_dirs: ModelDirs,

    /// 随包的方案目录（启动时找好的，见 [`schemes::find_bundled_schemes`]）；没有为 `None`。
    bundled_schemes: Option<PathBuf>,

    /// 装着的形码方案（名字给状态条与主题显示），配置没动它时不重读码表。
    scheme_slot: SchemeSlot,

    /// 进行中的模型加载；加载完接到 Engine 上就清掉。
    model_loader: Option<ModelLoader>,

    /// 上次套用的 `[model]`，变了才重载 / 卸载。
    applied_model: LocalModelConfig,

    /// 当前启用模型的目录文件快照：原地更新或补齐模型文件时自动热重载。
    applied_model_stamp: qingjian_platform::ModelFilesStamp,

    /// DLL 报来的聚焦会话光标前文：云联想按它带 `before` 上下文。TSF 只读光标前文，
    /// `after` 恒为空；组句结束 / 焦点切换即作废（新的组句 DLL 会再送）。
    surrounding_before: String,

    /// 重排的防抖 / 轮询进行态。
    rescore: RescoreState,

    /// 键位提示「卡住时显示」的进行态。
    key_hint: KeyHintState,

    /// 正在进行的这段组句的按键账；没在组句为 `None`。
    trace: Option<CompositionTrace>,
}

impl Router {
    pub fn new(mut engine: Engine, config: RouterConfig) -> Self {
        let english = config.english_mode && config.default_english;
        engine.set_pair_punctuation(config.pair_punctuation, config.english_pair_punctuation);
        Self {
            engine,
            config: RouterConfig {
                page_size: config.page_size.max(1),
                ..config
            },
            sessions: HashMap::new(),
            focused: None,
            composed: None,
            translation: None,
            pending_selection: None,
            clicked: None,
            selection_seq: 0,
            pending_caret: None,
            sentence: None,
            transpose_hint: None,
            transpose_hint_dismissed: false,
            notice: None,
            candidate_translation: None,
            highlight: 0,
            grid: None,
            focus: Focus::default(),
            navigated: false,
            reload: None,
            candidates: Box::new(NoopSink),
            status: Box::new(NoopStatusSink),
            english,
            vietnamese_mode: false,
            vietnamese: TelexComposer::default(),
            vietnamese_words: None,
            vietnamese_glossary: None,
            mode_session: None,
            app_modes: HashMap::new(),
            ime_active: false,
            ime_activity_seq: 0,
            last_rect: None,
            last_shown: None,
            panel: None,
            last_panel: None,
            trace: None,
            model_dirs: ModelDirs::default(),
            bundled_schemes: None,
            scheme_slot: SchemeSlot::default(),
            model_loader: None,
            applied_model: LocalModelConfig::default(),
            applied_model_stamp: Vec::new(),
            surrounding_before: String::new(),
            rescore: RescoreState::default(),
            key_hint: KeyHintState::default(),
        }
    }

    /// 下发给 DLL 的按键行为设置：`OpenSession` 的回包带一次，之后每拍 `SyncMode` 也跟着走，
    /// 所以 DLL 不用自己读配置文件，配置改了也不用重开会话。英文候选按这个会话的应用算。
    pub(super) fn input_settings(&self, session: SessionId) -> InputSettings {
        let app = self
            .sessions
            .get(&session)
            .and_then(|info| info.app.as_deref());
        InputSettings {
            toggle_punctuation: self.config.toggle_punctuation,
            switch_mode: self.config.switch_mode,
            english_mode: self.config.english_mode,
            double_shift_input: self.config.double_shift_input,
            shift_letter_compose: self.config.shift_letter_compose,
            restore_mode: self.config.default_english || self.config.remember_mode_per_app,
            toggle_traditional: self.config.toggle_traditional,
            symbol_panel: self.config.symbol_panel,
            english_candidates: self.config.english_candidates_in(app),
            predict: (self.config.cloud_enabled && self.engine.prediction_enabled())
                .then_some(self.config.predict),
            pronounce: self.config.pronounce,
            show_english_pronunciation: self.config.show_english_pronunciation,
            single_chars: self.config.single_chars,
            next_word: self.config.next_word,
            syllable_jump: self.config.syllable_jump,
            // 系统界面宿主里那扇 TSF 进程内候选窗由 DLL 自己画，字号 / 字重 / 动画只能由 Server 告诉它。
            candidate_font_size: self.config.font_sizes.candidate,
            preedit_font_size: self.config.font_sizes.preedit,
            annotation_font_size: self.config.font_sizes.annotation,
            index_font_size: self.config.font_sizes.index,
            candidate_weight: self.config.weights.candidate,
            preedit_weight: self.config.weights.preedit,
            annotation_weight: self.config.weights.annotation,
            index_weight: self.config.weights.index,
            reverse_above: self.config.reverse_above,
            candidate_skin: self.config.candidate_skin.clone(),
            tsf_log: self.config.log_level == LogLevel::Debug,
            zhuyin: self.config.zhuyin,
        }
    }

    /// 任务栏图标右键菜单打勾用的开关状态，随 `ModeSync` 每一拍下发。
    pub(super) fn indicator_state(&self) -> IndicatorState {
        IndicatorState {
            full_width_punctuation: self.config.full_width,
            english_full_width_punctuation: self.config.english_full_width,
            status_bar: self.config.status_enabled,
            update_available: self.update_available(),
            symbol_panel: self.panel_open(),
        }
    }

    pub fn set_candidate_sink(&mut self, sink: Box<dyn CandidateSink>) {
        sink.configure(self.config.render_settings());
        self.candidates = sink;
    }

    pub fn set_vietnamese_words(&mut self, words: Option<qingjian_dictionary::WordList>) {
        self.vietnamese_words = words;
    }

    pub fn set_vietnamese_glossary(
        &mut self,
        glossary: Option<qingjian_translate::LayeredTranslator>,
    ) {
        self.vietnamese_glossary = glossary;
    }

    /// 直接碰 Engine：测试里改模式键这类启动时才设的开关。
    pub fn engine_mut(&mut self) -> &mut Engine {
        &mut self.engine
    }

    pub fn set_status_sink(&mut self, sink: Box<dyn StatusSink>) {
        self.status = sink;
    }

    /// 处理一条消息；`None` 表示不用回话。到点顺带把学习数据落盘。
    pub fn handle(&mut self, message: ClientMessage) -> Option<ServerMessage> {
        let response = self.traced(message);
        self.engine.flush_learning_when_due();
        response
    }

    pub fn flush_learning(&mut self) {
        self.engine.flush_learning();
    }
}
