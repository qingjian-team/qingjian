//! Linux 会话路由：独立保存各上下文的组句，词库和学习服务保持单实例。本地整句模型在 `rescore`。

mod composed;
mod config;
mod display;
mod key;
mod linux;
mod message;
mod reload;
mod rescore;
mod schemes;
mod session;
mod trace;
mod translate;

use self::composed::Composed;
pub use self::config::RouterConfig;
use self::reload::{ConfigReload, ReloadTask};
pub use self::rescore::{ModelDirs, find_model};
use self::rescore::{ModelLoader, RescoreState};
use self::session::SessionInfo;
use self::translate::Translation;
use qingjian_core::Engine;
use qingjian_platform::logs::CompositionTrace;
use qingjian_platform::protocol::{ClientMessage, ServerMessage, SessionId};
use qingjian_platform::{LocalModelConfig, ModelFilesStamp, Scheme, SchemeSlot};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// 学习数据落盘间隔（与 macOS 壳一致）；Server 没有定时器，借消息节拍与主循环的 tick 看时间。
const LEARNING_FLUSH_INTERVAL: Duration = Duration::from_secs(60);

/// Fcitx5 输入上下文分派器；所有 Engine 操作都在 Server 主线程串行执行。
pub struct Router {
    /// 唯一的词库及学习服务，输入状态在会话切换时交换。
    engine: Engine,

    /// 按键及候选展示配置。
    config: RouterConfig,

    /// 会话表。
    sessions: HashMap<SessionId, SessionInfo>,

    /// 当前装入 Engine 的会话。
    focused: Option<SessionId>,

    /// 当前候选与 preedit。
    composed: Option<Composed>,

    /// 当前高亮的跨页下标。
    highlight: usize,

    /// 本轮是否已主动移动候选。
    navigated: bool,

    /// 云端返回的整句补全。
    sentence: Option<String>,

    /// 当前焦点中的选区翻译评审。
    translation: Option<Translation>,

    /// 插件选区请求标识，防止旧回复跨会话生效。
    selection_seq: u64,

    pending_selection: Option<(SessionId, u64)>,

    /// 删除候选等操作提示。
    notice: Option<String>,

    /// 全服务帧号递增，关闭再开不会复用展示身份。
    display_revision: u64,

    /// 最近一次学习落盘的时刻。
    last_flush: Instant,

    /// 本地模型（下载目录与随包根）。
    model_dirs: ModelDirs,

    /// 已应用的 `[model]` 配置（热加载时比对有没有变）。
    applied_model: LocalModelConfig,

    /// 已应用模型目录的一级文件快照（检测原地下载 / 更新）。
    applied_model_stamp: ModelFilesStamp,

    /// 进行中的模型加载；加载完接到 Engine 上就清掉。
    model_loader: Option<ModelLoader>,

    /// 当前组句期间缓存的应用光标前文（保留跨鼠标选词的上下文，组句结束清掉）。
    surrounding_before: Option<String>,

    /// 重排的防抖 / 轮询进行态。
    rescore: RescoreState,

    /// 配置热加载；没开（测试）为 `None`。
    reload: Option<ConfigReload>,

    /// 至多一个后台扫描与资源加载任务；输入线程只尝试领取结果。
    reload_task: Option<ReloadTask>,

    scheme_slot: SchemeSlot,

    scheme: Scheme,

    /// 正在进行的这段组句的按键账；没在组句为 `None`。
    trace: Option<CompositionTrace>,
}

impl Router {
    pub fn new(engine: Engine, mut config: RouterConfig) -> Self {
        config.page_size = config.page_size.clamp(1, qingjian_platform::MAX_PAGE_SIZE);
        if !engine.prediction_enabled() {
            config.cloud_slots = 0;
        }
        Self {
            engine,
            config,
            sessions: HashMap::new(),
            focused: None,
            composed: None,
            highlight: 0,
            navigated: false,
            sentence: None,
            translation: None,
            selection_seq: 0,
            pending_selection: None,
            notice: None,
            display_revision: 0,
            last_flush: Instant::now(),
            model_dirs: ModelDirs::default(),
            applied_model: LocalModelConfig::default(),
            applied_model_stamp: Vec::new(),
            model_loader: None,
            surrounding_before: None,
            rescore: RescoreState::default(),
            reload: None,
            reload_task: None,
            scheme_slot: SchemeSlot::default(),
            scheme: Scheme::Pinyin,
            trace: None,
        }
    }
    /// 一条客户端消息；无需答复的通知返回 None。
    pub fn handle(&mut self, message: ClientMessage) -> Option<ServerMessage> {
        let response = self.traced(message);
        if self.last_flush.elapsed() >= LEARNING_FLUSH_INTERVAL {
            self.flush_learning();
        }
        response
    }
    pub fn flush_learning(&mut self) {
        self.engine.flush_learning();
        self.last_flush = Instant::now();
    }
    /// 到点了：看配置改没改、接上加载好的模型、推进重排、收释义兜底、到点落盘学习（输入停止后也不能一直不落盘）。
    /// 主循环超时与插件的 `Poll` 都会调。
    pub fn tick(&mut self) {
        self.poll_config_reload();
        self.attach_loaded_model();
        self.advance_rescoring();
        self.poll_prediction();
        let learned = self.engine.poll_glosses();
        if learned > 0 {
            tracing::info!(learned, "释义兜底写入个人释义表");
        }
        if self.last_flush.elapsed() >= LEARNING_FLUSH_INTERVAL {
            self.flush_learning();
        }
    }
    pub(super) fn full_width_for(&self, english: bool) -> bool {
        if english {
            self.config.english_full_width
        } else {
            self.config.full_width
        }
    }
}

impl Drop for Router {
    fn drop(&mut self) {
        let sessions = self.sessions.keys().copied().collect::<Vec<_>>();
        for session in sessions {
            self.close_session(session);
        }
        self.flush_learning();
    }
}
