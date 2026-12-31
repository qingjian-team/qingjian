//! 文本服务对象 [`TextService`]：每线程一个，实现 `ITfTextInputProcessor`（激活 / 停用，[`processor`]）、
//! `ITfKeyEventSink`（收键，[`key_sink`]）与显示属性提供者（[`display`]）。
//! 连 Server 在 [`connection`]，中英模式在 [`mode`]，往文档写字在 [`document`]，符号面板的开关状态在 [`panel`]。

mod composing_keys;
mod connection;
mod display;
mod document;
mod key_sink;
pub(crate) mod launch;
mod menu;
mod mode;
mod next;
mod panel;
mod processor;
mod punctuation;

use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::POINT;
use windows::Win32::UI::TextServices::{
    ITfContext, ITfDisplayAttributeProvider, ITfKeyEventSink, ITfLangBarItemButton, ITfSource,
    ITfTextInputProcessor, ITfThreadMgr,
};
use windows::core::{ComObject, implement};

use qingjian_platform::KeyCombo;
use qingjian_platform::protocol::{IndicatorState, InputSettings};

use super::ModuleLock;
use super::composition::Shared;
use super::key::KeyTap;
use super::mode::ModeState;
use super::mode::sink::Advice;
use super::poll::PollTimer;
use crate::client::EngineClient;
use crate::client::pipe::PipeStream;

/// 连 Server 的会话客户端，与编辑会话 / 轮询定时器共享（STA 单线程）。连不上时为 `None`，键照样放行。
pub(crate) type SharedClient = Rc<RefCell<Option<EngineClient<PipeStream>>>>;

/// 连不上 Server 后隔多久再试（每次尝试都在应用的 UI 线程上，不能每键都试）。
const RECONNECT_INTERVAL: Duration = Duration::from_secs(2);

/// 自启拉起 Server 后继续吞「可能是拼音」的键的宽限：正常拉起一两秒内就监听，
/// 超过这段还连不上多半是冷启动被杀软拖慢或起失败——继续吞就是死键盘，放行字母（英文直通）更好。
const LAUNCH_GRACE: Duration = Duration::from_secs(3);

/// 一个 TSF 文本服务实例（每线程一个）。
#[implement(ITfTextInputProcessor, ITfKeyEventSink, ITfDisplayAttributeProvider)]
pub struct TextService {
    /// 激活时拿到的线程管理器，停用时用它反注册。
    thread_mgr: RefCell<Option<ITfThreadMgr>>,

    /// TSF 分配的 client id。
    client_id: Cell<u32>,

    /// 引擎层。
    engine: SharedClient,

    /// 跨按键存活的组句状态。
    shared: Rc<Shared>,

    /// 云联想轮询定时器；挂失败时为 `None`，退化为只在按键时收云结果。
    poll_timer: RefCell<Option<PollTimer>>,

    /// 上次连 Server 失败的时间，按 [`RECONNECT_INTERVAL`] 退避。
    last_connect_failure: Cell<Option<Instant>>,

    /// 中 / 英模式（单击切换键翻转，见 `[shortcut] switch_mode`），与语言栏按钮共用。
    mode_state: Rc<ModeState>,

    /// 登记在系统语言栏上的中 / 英按钮；停用时反注册。
    mode_button: RefCell<Option<ITfLangBarItemButton>>,

    /// 「输入法开 / 关」compartment 的事件回调；停用时撤掉。
    mode_sink: RefCell<Option<Advice>>,

    /// 线程焦点通知（source + cookie），见 [`super::focus`]；停用时撤掉。
    focus_sink: RefCell<Option<(ITfSource, u32)>>,

    /// 线程内文档 / 上下文焦点通知（source + cookie），见 [`super::context_focus`]；停用时撤掉。
    context_focus_sink: RefCell<Option<(ITfSource, u32)>>,

    /// 单击中英切换键切中英的判定。
    key_tap: KeyTap,

    /// 语言 profile 通知挂上后的 cookie；挂一次就够（见 [`super::profile`]）。
    profile_cookie: Cell<Option<u32>>,

    /// 登记成保留键的「翻译选中文字」组合；停用时撤掉（见 [`preserved`](crate::com::key::preserved)）。
    translate_combo: Cell<Option<KeyCombo>>,

    /// 登记成保留键的「翻译组」组合（没在组句时打开符号面板的翻译组）。
    translate_panel_combo: Cell<Option<KeyCombo>>,

    /// 已登记的简繁切换键，配置变化时原地替换。
    traditional_combo: Cell<Option<KeyCombo>>,

    /// Ctrl + Alt + Space 切换键当前是否已登记为保留键（`[shortcut] switch_mode` 勾了它时才有）。
    switch_preserved: Cell<bool>,

    /// 已登记的标点切换保留键。
    punctuation_combo: Cell<Option<KeyCombo>>,

    /// 已成功登记的手动 AI 保留键；设置未变时也可补登记。
    predict_combo: Cell<Option<KeyCombo>>,

    /// 已登记的带 Alt 发音保留键；只在组句时接管。
    pronounce_combo: Cell<Option<KeyCombo>>,

    /// 组句期间动态登记的单字模式保留键；退出组句立即撤掉。
    single_chars_preserved: Cell<Option<KeyCombo>>,

    /// 组句期间动态登记的按词跳保留键；退出组句立即撤掉。
    next_word_preserved: Cell<Option<KeyCombo>>,

    /// 组句期间动态登记的按音节首字母跳光标保留键位图（bit 0 = `'a'` .. bit 25 = `'z'`）。
    syllable_jump_preserved: Cell<u32>,

    /// 刚补完一对空成对符号时瞬态登记的 `VK_BACK` 保留键；下一键 / 退格命中 / 失焦立即撤掉。
    pair_backspace_preserved: Cell<bool>,

    /// 上一个键所在的上下文是被哪个标记禁了键盘；没禁为 `None`。
    keyboard_disabled_reason: Cell<Option<&'static str>>,

    /// 上一次应用过的按键行为设置；与 Server 下发的一致时就不重复应用
    /// （每一拍 `SyncMode` 都带着它，见 [`TextService_Impl::apply_input_settings`]）。
    input_settings: RefCell<Option<InputSettings>>,

    /// 自启拉起请求后继续吞拼音键的宽限截止时刻；到点还没连上就放行字母（见 [`super::key_sink`]）。
    /// 连上即清；拉不起 Server（[`launch::LaunchOutcome::Refused`](self::launch::LaunchOutcome)）立即过期。
    launch_grace_until: Cell<Option<Instant>>,

    /// 宽限过期的「放行」只记一次日志，别每个键都刷一行。
    launch_grace_logged: Cell<bool>,

    /// `OnTestKeyDown` 预问 Server 后若要吃，缓存结果供紧接着的 `OnKeyDown` 直接应用，避免重查一次
    /// （数字 / 标点、组句外直通与按音节首字母跳光标共用）；Passthrough 的在 Test 里直接放行、不缓存。
    pending_preflight: RefCell<Option<next::Next>>,

    /// 组句外预问过 Server 的键最近一次的消息指纹 `(vk, lparam, GetMessageTime)`：
    /// WinForms / `msctf` 可能对同一条 `WM_KEYDOWN` 调两次 `OnTestKeyDown`，去重避免退格被多扣一次、成对引号翻两次。
    last_passthrough_key: Cell<Option<(u32, isize, i32)>>,

    _lock: ModuleLock,
}

thread_local! {
    /// 本线程当前激活的文本服务，供 compartment 回调 / 轮询定时器切模式。`Activate` 设、`Deactivate` 清。
    /// 应用退出时 TSF 不调 `Deactivate`，留着的服务不能在线程局部析构里放：那时 TSF 自己正在拆，
    /// 往它身上 `Release` 会让宿主 fail-fast（#593 的 Word 退出报错），所以 `ManuallyDrop` 不析构。
    static ACTIVE: ManuallyDrop<RefCell<Option<ComObject<TextService>>>> =
        const { ManuallyDrop::new(RefCell::new(None)) };
}

fn with_active(f: impl FnOnce(&TextService_Impl)) {
    let service = ACTIVE.with(|active| active.borrow().clone());
    if let Some(service) = service {
        f(&service);
    }
}

/// 用户点了语言栏的中 / 英按钮（见 [`ModeButton`](crate::com::mode::ModeButton)）：翻转模式。
pub(super) fn toggle_mode() {
    with_active(|service| service.set_english_mode(!service.mode_state.english()));
}

/// 右键点了语言栏的中 / 英按钮：在 `point`（屏幕坐标）弹菜单。
pub(super) fn show_indicator_menu(point: POINT) {
    with_active(|service| service.show_indicator_menu(point));
}

/// 「输入法开 / 关」compartment 变了（见 [`sink`](crate::com::mode::sink)）：系统的 Ctrl + Space。
pub(super) fn on_keyboard_open_changed() {
    with_active(TextService_Impl::sync_from_keyboard_open);
}

/// 本线程得到 / 失去了键盘焦点（见 [`super::focus`]）。失去时落定组句（[`TextService_Impl::set_focus`]）。
pub(super) fn on_thread_focus(foreground: bool) {
    with_active(|service| service.set_focus(foreground));
}

/// 同一线程里文档 / 上下文焦点变了（切标签页、点地址栏等）：收掉旧上下文的组句与候选窗。
pub(super) fn on_context_focus(context: Option<ITfContext>) {
    with_active(|service| service.context_focus_changed(context));
}

/// 轮询发现前台会话没连着 Server（见 [`super::poll`]）：补连一次。
pub(super) fn on_reconnect_tick() {
    with_active(|service| {
        service.resolve_pending_shift();
        service.ensure_connected();
    });
}

/// 每拍落实超过 150 ms 的 Shift 单击。
pub(super) fn on_shift_tick() {
    with_active(TextService_Impl::resolve_pending_shift);
}

/// 轮询在前台的一拍（见 [`super::poll`]）：任务栏深浅变了就让中 / 英图标重画。
pub(super) fn on_theme_tick() {
    with_active(|service| service.mode_state.follow_taskbar_theme());
}

/// 轮询在前台的一拍、模式已跟上 Server（见 [`super::poll`]）：转换模式不一致就写回。
pub(super) fn on_indicator_tick() {
    with_active(TextService_Impl::restore_indicator);
}

/// 轮询取到了 Server 的全局模式（见 [`super::poll`]）；与当前相同就不动。
pub(super) fn on_mode_sync(english: bool, vietnamese: Option<bool>) {
    with_active(|service| service.adopt_mode(english, vietnamese));
}

/// 轮询取回了 Server 下发的按键行为设置（见 [`super::poll`]）：切换键 / 内置英文模式改了就地应用。
pub(super) fn on_input_settings(input: InputSettings) {
    with_active(|service| service.apply_input_settings(input));
}

/// 轮询取回了右键菜单打勾用的开关状态。
pub(super) fn on_indicator_state(state: IndicatorState) {
    with_active(|service| service.apply_indicator_state(state));
}

/// 组句状态或可跳转首字母集合变了：按当前状态同步组句期动态保留键。
pub(super) fn on_composing_keys_changed() {
    with_active(TextService_Impl::sync_composing_preserved_keys);
}

impl TextService {
    #[allow(clippy::new_without_default)] // 有占模块引用的副作用
    pub fn new() -> Self {
        let engine: SharedClient = Rc::new(RefCell::new(None));
        Self {
            thread_mgr: RefCell::new(None),
            client_id: Cell::new(0),
            shared: Shared::new(engine.clone()),
            engine,
            poll_timer: RefCell::new(None),
            last_connect_failure: Cell::new(None),
            mode_state: ModeState::new(),
            mode_button: RefCell::new(None),
            mode_sink: RefCell::new(None),
            focus_sink: RefCell::new(None),
            context_focus_sink: RefCell::new(None),
            key_tap: KeyTap::default(),
            profile_cookie: Cell::new(None),
            translate_combo: Cell::new(None),
            translate_panel_combo: Cell::new(None),
            traditional_combo: Cell::new(None),
            switch_preserved: Cell::new(false),
            punctuation_combo: Cell::new(None),
            predict_combo: Cell::new(None),
            pronounce_combo: Cell::new(None),
            single_chars_preserved: Cell::new(None),
            next_word_preserved: Cell::new(None),
            syllable_jump_preserved: Cell::new(0),
            pair_backspace_preserved: Cell::new(false),
            keyboard_disabled_reason: Cell::new(None),
            input_settings: RefCell::new(None),
            launch_grace_until: Cell::new(None),
            launch_grace_logged: Cell::new(false),
            pending_preflight: RefCell::new(None),
            last_passthrough_key: Cell::new(None),
            _lock: ModuleLock::new(),
        }
    }
}
