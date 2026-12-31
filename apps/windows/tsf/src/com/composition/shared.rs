use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::TextServices::{ITfComposition, ITfContext};
use windows::core::Interface;

use qingjian_platform::protocol::{Frame, ScreenRect};

use crate::com::candidate_list::CandidateList;
use crate::com::candidates::{CandidateWindow, Style};
use crate::com::log::log;
use crate::com::service::SharedClient;

/// 方向键挪光标（`SendInput`）落到应用并回传 TSF 选区前的防竞态窗口；快速连敲 `（）` 时用它抵消左移，避免误重插右半边。
const RECENT_INJECTED_LEFT_TTL: Duration = Duration::from_millis(250);

/// 每一键的补报上限：轮询一拍 80 ms，六次约半秒，足够等到 AutoCAD 这类宿主算完组句文字的排版，
/// 同时避免对始终不给光标的宿主持续空转。
const MAX_ANCHOR_RETRIES: u8 = 6;

#[derive(Default)]
struct RecentLefts {
    deadlines: VecDeque<Instant>,
}

impl RecentLefts {
    fn record(&mut self, count: u32, now: Instant) {
        self.prune(now);
        let deadline = now + RECENT_INJECTED_LEFT_TTL;
        for _ in 0..count {
            self.deadlines.push_back(deadline);
        }
    }

    fn take(&mut self, now: Instant) -> bool {
        self.prune(now);
        self.deadlines.pop_front().is_some()
    }

    fn clear(&mut self) {
        self.deadlines.clear();
    }

    fn prune(&mut self, now: Instant) {
        while self
            .deadlines
            .front()
            .is_some_and(|deadline| now > *deadline)
        {
            self.deadlines.pop_front();
        }
    }
}

/// `TextService`、编辑会话、组句 sink、轮询定时器之间共享的组句状态（STA 单线程，`Rc` 传递）。
pub(crate) struct Shared {
    /// 当前活动的组句，跨按键存活。
    composition: RefCell<Option<ITfComposition>>,

    /// 最近一次写进文档的组句文字；符号面板翻译组的译文靠轮询送来，对比它才知道要不要补写。
    preedit: RefCell<String>,

    /// Server 上次回的帧非空；决定 `OnTestKeyDown` 要不要吃功能键。
    composing: Cell<bool>,

    /// 上一记退格刚把组句删空（Server 回 `Deleted`、`composing` 随之变 false）。
    ///
    /// 只有这个状态为真时，自动重复的退格才该被吃下来交给 Server 判 ——
    /// 否则会把系统自己的自动重复打断，没在组句时长按退格就只删得掉一个字（issue #932）。
    emptied_backspace: Cell<bool>,

    /// 这一段最近报给 Server 的候选窗锚点：之后量不到光标时沿用它，不追着鼠标走。组句结束时清掉。
    anchor: Cell<Option<ScreenRect>>,

    /// 上一拍报位置时没量到可信矩形：由轮询定时器隔一拍补量（#167）。
    anchor_retry: Cell<bool>,

    /// 本键已补报的次数：避免对始终不给光标的宿主持续重试。
    anchor_retries: Cell<u8>,

    /// 这一段的输入框状态（私密与否、光标前文）已经报给 Server 了。
    /// 行内模式下靠「组句刚起」判断，`preedit = window` 模式应用里没有组句，得另记一个标记。
    context_reported: Cell<bool>,

    /// 当前上下文声明了私密 / 密码 / PIN（`IS_PRIVATE`、`IS_PASSWORD` 等）：即使开了 debug 日志也不记输入事件。
    /// 同一上下文里保留到换输入框或失焦，确保连续输入下一段时的首键同样静音。
    private: Cell<bool>,

    /// 当前输入框起组句时读到过光标前的字：之后读到空前文才当作文档清空了（见 [`crate::com::edit::surrounding_to_report`]）。
    /// 换输入框或失焦时清掉。
    context_readable: Cell<bool>,

    /// Server 上次回的帧说面板停在翻译框（[`Frame::panel_text_box`]）：Ctrl+A 交给 Server 全选框里的字。
    text_box: Cell<bool>,

    /// 当前组句中可被 `Ctrl + 字母` 命中的音节首字母位图（bit 0 = `'a'` .. bit 25 = `'z'`）。
    syllable_jump_mask: Cell<u32>,

    /// 「翻译选中文字」评审进行中：所有键交给 Server 定接受 / 取消，轮询定时器照常拉云端译文。
    translating: Cell<bool>,

    /// 最近一次收键的文档上下文；失焦 / 停用回调不带上下文，落定拼音要用它。
    last_context: RefCell<Option<ITfContext>>,

    /// 本会话最近已上屏、尚未被组句外退格或直通分隔键清完的字符数上限（截断到 64）。
    /// 大于 0 时，组句外的空格 / 回车 / 退格 / Shift 大写会先通知 Server 同步上下文，再把键放行给应用。
    recent_commit_chars: Cell<usize>,

    /// 见 [`Self::after_digit`]。
    after_digit: Cell<bool>,

    /// 组句被应用强行终止过：拼音已成普通文本，但 Server 的缓冲还在，下次说话前先让它清空。
    server_stale: Cell<bool>,

    /// 本线程当前有键盘焦点（`OnSetFocus`）；轮询定时器只在前台时问状态条的切模式请求。
    foreground: Cell<bool>,

    /// 给 Chromium 系应用挪光标时模拟的 Shift 事件还有几个没经过击键 sink；它们不算用户按的，单击 Shift 的判定要跳过。
    injected_shift: Cell<u32>,

    /// 刚刚经 `SendInput` 发出的左方向键过期时间（[`RECENT_INJECTED_LEFT_TTL`] 内）；
    /// 快速连敲 `（）` 时宿主尚未把左移后的选区同步回 TSF，凭此直接按跳过右半边处理，避免落出 `（））`。
    recent_injected_lefts: RefCell<RecentLefts>,

    /// 最近一次补全成对符号的时间，供读不到后文的宿主在短窗口内退格双删判断。
    last_pair_insert: Cell<Option<Instant>>,

    /// 刚补完一对空成对符号、尚未按下其他键：驱动 `GUID_PAIR_BACKSPACE` 瞬态保留键登记，
    /// 让系统自带的记事本、Chromium 系应用这类组句外不转发 `VK_BACK` 的宿主也能触发空对退格双删。
    pair_backspace_armed: Cell<bool>,

    /// 刚经 `SendInput` 回灌的 `VK_BACK` 还没经过 `OnTestKeyDown`：避免 `preflight_passthrough` 重复报给 Server。
    injected_backspace: Cell<bool>,

    /// 与 `TextService` 共用的引擎客户端；DLL 侧结束组句时要通知 Server 收候选窗口（它无从知晓）。
    client: SharedClient,

    /// 给自己画候选的应用（全屏游戏）的候选列表；应用自己画时不报光标位置，Server 就不画候选窗。
    candidate_list: CandidateList,

    /// 系统界面宿主里的进程内候选窗；只在 `immersive` 为真时建、显示。
    candidate_window: RefCell<Option<CandidateWindow>>,

    /// 最近一帧：轮询送来新帧时进程内候选窗按它原地重画（那时没有按键、也没有编辑会话）。
    last_frame: RefCell<Frame>,

    /// 进程内候选窗这一段的锚点（组句范围的屏幕矩形）。
    candidate_anchor: Cell<Option<ScreenRect>>,

    /// Server 下发的候选窗画法（字号 / 字重 / 倒排 / 主题配色）。
    candidate_style: RefCell<Style>,

    /// 当前这一段是不是系统界面宿主（Server 自绘窗会被盖住）。
    immersive: Cell<bool>,
}

impl Shared {
    pub(crate) fn new(client: SharedClient) -> Rc<Self> {
        Rc::new(Self {
            composition: RefCell::new(None),
            preedit: RefCell::new(String::new()),
            composing: Cell::new(false),
            emptied_backspace: Cell::new(false),
            anchor: Cell::new(None),
            anchor_retry: Cell::new(false),
            anchor_retries: Cell::new(0),
            context_reported: Cell::new(false),
            private: Cell::new(false),
            context_readable: Cell::new(false),
            text_box: Cell::new(false),
            syllable_jump_mask: Cell::new(0),
            translating: Cell::new(false),
            last_context: RefCell::new(None),
            recent_commit_chars: Cell::new(0),
            after_digit: Cell::new(false),
            server_stale: Cell::new(false),
            foreground: Cell::new(false),
            injected_shift: Cell::new(0),
            recent_injected_lefts: RefCell::new(RecentLefts::default()),
            last_pair_insert: Cell::new(None),
            pair_backspace_armed: Cell::new(false),
            injected_backspace: Cell::new(false),
            client,
            candidate_list: CandidateList::default(),
            candidate_window: RefCell::new(None),
            last_frame: RefCell::new(Frame::default()),
            candidate_anchor: Cell::new(None),
            candidate_style: RefCell::new(Style::default()),
            immersive: Cell::new(false),
        })
    }

    pub(crate) fn candidate_list(&self) -> &CandidateList {
        &self.candidate_list
    }

    pub(crate) fn foreground(&self) -> bool {
        self.foreground.get()
    }

    pub(crate) fn set_foreground(&self, value: bool) {
        self.foreground.set(value);
    }

    pub(crate) fn last_context(&self) -> Option<ITfContext> {
        self.last_context.borrow().clone()
    }

    /// 这个上下文是不是当前最近一次收键的上下文；切换标签页 / 地址栏后旧上下文的迟到回调据此作废。
    pub(crate) fn is_current_context(&self, context: &ITfContext) -> bool {
        self.last_context
            .borrow()
            .as_ref()
            .is_some_and(|current| current.as_raw() == context.as_raw())
    }

    pub(crate) fn set_last_context(&self, context: Option<ITfContext>) {
        let mut slot = self.last_context.borrow_mut();
        let same = match (slot.as_ref(), context.as_ref()) {
            (Some(old), Some(new)) => old.as_raw() == new.as_raw(),
            _ => false,
        };
        if !same {
            self.private.set(false);
            self.context_readable.set(false);
            // 换了文档或输入框：上一个输入框的位置在这里没有意义。
            self.anchor.set(None);
            self.reset_anchor_retry();
        }
        *slot = context;
    }

    pub(crate) fn is_private(&self) -> bool {
        self.private.get()
    }

    pub(crate) fn set_private(&self, value: bool) {
        self.private.set(value);
    }

    pub(crate) fn take_server_stale(&self) -> bool {
        self.server_stale.replace(false)
    }

    pub(crate) fn preedit(&self) -> String {
        self.preedit.borrow().clone()
    }

    pub(crate) fn set_preedit(&self, text: &str) {
        text.clone_into(&mut self.preedit.borrow_mut());
    }

    pub(crate) fn composing(&self) -> bool {
        self.composing.get()
    }

    /// 上一记退格把组句删空了：下一记自动重复要吞掉交给 Server 判（issue #932）。
    pub(crate) fn emptied_backspace(&self) -> bool {
        self.emptied_backspace.get()
    }

    /// 记下这一记退格有没有把组句删空。
    pub(crate) fn set_emptied_backspace(&self, value: bool) {
        self.emptied_backspace.set(value);
    }

    pub(crate) fn set_composing(&self, value: bool) {
        self.composing.set(value);
        // 新一段组句开始：「刚删空」属于上一段，到此作废
        if value {
            self.emptied_backspace.set(false);
        }
        // 组句结束：下一段重新报输入框状态、重新定锚点；进程内候选窗与组句期保留键一并收起。
        if !value {
            self.text_box.set(false);
            self.syllable_jump_mask.set(0);
            self.context_reported.set(false);
            self.anchor.set(None);
            self.hide_remote_candidates();
            crate::com::service::on_composing_keys_changed();
        }
    }

    pub(crate) fn anchor(&self) -> Option<ScreenRect> {
        self.anchor.get()
    }

    pub(crate) fn set_anchor(&self, anchor: Option<ScreenRect>) {
        self.anchor.set(anchor);
    }

    /// 上一拍是否待补报：没量到可信矩形时置位（#167）。
    pub(crate) fn anchor_retry(&self) -> bool {
        self.anchor_retry.get()
    }

    pub(crate) fn set_anchor_retry(&self, value: bool) {
        self.anchor_retry.set(value);
    }

    /// 每键重新计数。
    pub(crate) fn reset_anchor_retry(&self) {
        self.anchor_retry.set(false);
        self.anchor_retries.set(0);
    }

    /// 记一次补报；超过上限返回 `false`。
    pub(crate) fn count_anchor_retry(&self) -> bool {
        let next = self.anchor_retries.get() + 1;
        if next > MAX_ANCHOR_RETRIES {
            return false;
        }
        self.anchor_retries.set(next);
        true
    }

    pub(crate) fn context_readable(&self) -> bool {
        self.context_readable.get()
    }

    pub(crate) fn set_context_readable(&self) {
        self.context_readable.set(true);
    }

    pub(crate) fn context_reported(&self) -> bool {
        self.context_reported.get()
    }

    pub(crate) fn set_context_reported(&self, value: bool) {
        self.context_reported.set(value);
    }

    /// 按 Server 回的帧记下在不在组句、面板是不是停在翻译框，并留下最近一帧给进程内候选窗重画。
    pub(crate) fn follow_frame(&self, frame: &Frame) {
        self.set_last_frame(frame);
        self.syllable_jump_mask.set(frame.syllable_jump_mask);
        self.set_composing(!frame.is_empty());
        self.text_box.set(frame.panel_text_box);
        crate::com::service::on_composing_keys_changed();
    }

    pub(crate) fn syllable_jump_mask(&self) -> u32 {
        self.syllable_jump_mask.get()
    }

    /// Server 下发了新的画法（字号 / 字重 / 倒排 / 主题配色）：登记下来，进程内候选窗按新值重建并按最近一帧重画。
    pub(crate) fn set_candidate_style(&self, style: Style) {
        if *self.candidate_style.borrow() == style {
            return;
        }
        *self.candidate_style.borrow_mut() = style.clone();
        if let Some(window) = self.candidate_window.borrow().as_ref() {
            window.set_style(style);
        }
        self.refresh_remote();
    }

    /// 最近一帧：轮询送来新帧时进程内候选窗按它原地重画。
    pub(crate) fn set_last_frame(&self, frame: &Frame) {
        *self.last_frame.borrow_mut() = frame.clone();
    }

    /// 这一段落在系统界面宿主里：候选窗改由本进程画，不把光标位置报给 Server（它那扇会被盖住）。
    pub(crate) fn show_remote_candidates(&self, anchor: ScreenRect, host: u64) {
        // 换宿主（开始屏幕 → 任务栏搜索等）：旧窗的 owner 是旧宿主，z-band 跟着旧的走，重建。
        let same_host = self
            .candidate_window
            .borrow()
            .as_ref()
            .is_some_and(|window| window.host().0 as u64 == host);
        if !same_host {
            self.hide_remote_candidates();
            // 先放掉旧窗：它的 `Drop` 会清掉点击状态，不能让它清到新窗头上。
            *self.candidate_window.borrow_mut() = None;
            match CandidateWindow::new(HWND(host as _), self.client.clone()) {
                Ok(window) => {
                    window.set_style(self.candidate_style.borrow().clone());
                    *self.candidate_window.borrow_mut() = Some(window);
                    log(&format!("tsf candidate window created host={host:#x}"));
                }
                Err(error) => log(&format!(
                    "failed to create tsf candidate window, keeping server drawing: {error}"
                )),
            }
        }
        self.immersive.set(self.candidate_window.borrow().is_some());
        self.candidate_anchor.set(Some(anchor));
        self.refresh_remote();
    }

    /// 按最近一帧与锚点重画进程内候选窗；没在组句 / 没有锚点时收起。
    pub(crate) fn refresh_remote(&self) {
        if !self.immersive.get() {
            return;
        }
        let anchor = self.candidate_anchor.get();
        let window = self.candidate_window.borrow();
        let Some(window) = window.as_ref() else {
            return;
        };
        let frame = self.last_frame.borrow();
        // 符号面板由 Server 画（这一帧的候选是空壳），本进程这扇窗让位。
        match anchor {
            Some(anchor) if !frame.is_empty() && !frame.symbol_panel => {
                window.show(&frame, rect(anchor));
            }
            _ => window.hide(),
        }
    }

    /// 候选是不是正由本进程这扇窗画。
    pub(crate) fn remote_active(&self) -> bool {
        self.immersive.get() && self.candidate_window.borrow().is_some()
    }

    /// 收起进程内候选窗（组句结束 / 换回普通宿主）。
    pub(crate) fn hide_remote_candidates(&self) {
        self.immersive.set(false);
        if let Some(window) = self.candidate_window.borrow().as_ref() {
            window.hide();
        }
    }

    pub(crate) fn text_box(&self) -> bool {
        self.text_box.get()
    }

    pub(crate) fn translating(&self) -> bool {
        self.translating.get()
    }

    pub(crate) fn set_translating(&self, value: bool) {
        if self.translating.replace(value) != value {
            crate::com::service::on_composing_keys_changed();
        }
    }

    /// 通知 Server 收起候选窗口。引擎正被别处借着或没连上时静默跳过。
    pub(crate) fn hide_candidates(&self) {
        if let Ok(mut guard) = self.client.try_borrow_mut()
            && let Some(client) = guard.as_mut()
        {
            let _ = client.hide_candidates();
        }
    }

    pub(crate) fn ignore_shift_events(&self, count: u32) {
        self.injected_shift.set(self.injected_shift.get() + count);
    }

    /// 失焦时清掉：模拟的 Shift 没回到本线程（焦点刚好切走），留着会吞掉用户之后真按的一次。
    pub(crate) fn clear_injected_shift(&self) {
        self.injected_shift.set(0);
        self.injected_backspace.set(false);
        self.recent_injected_lefts.borrow_mut().clear();
        self.clear_pair_insert();
    }

    pub(crate) fn note_injected_backspace(&self) {
        self.injected_backspace.set(true);
    }

    pub(crate) fn take_injected_backspace(&self) -> bool {
        self.injected_backspace.replace(false)
    }

    /// 记下刚经 `SendInput` 发出的左方向键次数，供随后紧跟的右半边跳过与空对退格双删防竞态。
    pub(super) fn note_injected_left(&self, count: u32) {
        self.recent_injected_lefts
            .borrow_mut()
            .record(count, Instant::now());
    }

    /// 刚刚（[`RECENT_INJECTED_LEFT_TTL`] 内）发过左方向键：消费一次记录并返回 `true`。
    pub(crate) fn take_recent_injected_left(&self) -> bool {
        self.recent_injected_lefts.borrow_mut().take(Instant::now())
    }

    /// 记下刚补全了一对成对符号的时间，并挂起瞬态退格保留键（所有宿主都走它）。
    pub(super) fn note_pair_insert(&self) {
        self.last_pair_insert.set(Some(Instant::now()));
        if !self.pair_backspace_armed.replace(true) {
            crate::com::service::on_composing_keys_changed();
        }
    }

    /// 是否需要保持瞬态退格保留键（刚补完空对且尚未按下别的键）。
    pub(crate) fn pair_backspace_armed(&self) -> bool {
        self.pair_backspace_armed.get()
    }

    /// 撤掉瞬态退格保留键（保留 `last_pair_insert` 给紧随的异步编辑会话判 2s 短窗口）。
    pub(crate) fn disarm_pair_backspace(&self) {
        if self.pair_backspace_armed.replace(false) {
            crate::com::service::on_composing_keys_changed();
        }
    }

    /// 清除最近一次补全成对符号的时间记录并撤掉瞬态退格保留键。
    pub(crate) fn clear_pair_insert(&self) {
        self.last_pair_insert.set(None);
        self.disarm_pair_backspace();
    }

    /// 消费最近一次补全成对符号的时间记录，返回是否仍在 `window` 短窗口内。
    pub(super) fn take_recent_pair_insert_within(&self, window: Duration) -> bool {
        self.last_pair_insert
            .take()
            .is_some_and(|at| at.elapsed() <= window)
    }

    /// 这个 Shift 事件是模拟的：消耗一个计数并返回 `true`。
    pub(crate) fn take_injected_shift(&self) -> bool {
        let left = self.injected_shift.get();
        self.injected_shift.set(left.saturating_sub(1));
        left > 0
    }

    pub(crate) fn has_composition(&self) -> bool {
        self.composition.borrow().is_some()
    }

    /// clone 出来再用，别把 `borrow()` 挂在 match 上（分支里再 `borrow_mut` 会 panic）。
    pub(crate) fn composition(&self) -> Option<ITfComposition> {
        self.composition.borrow().clone()
    }

    pub(super) fn set_composition(&self, composition: Option<ITfComposition>) {
        *self.composition.borrow_mut() = composition;
    }

    /// 上下文切走：把旧组句句柄从共享状态摘下，避免新上下文误用；
    /// 旧上下文迟到的提交会话已经捕获了自己的句柄，仍能落回旧文档。
    pub(crate) fn detach_composition(&self) {
        *self.composition.borrow_mut() = None;
    }

    pub(super) fn take_composition(&self) -> Option<ITfComposition> {
        self.composition.borrow_mut().take()
    }

    /// 组句结束（应用终止组句 / 断线 / 失焦上屏）：不再当作在组句，收起应用的候选列表，并让 Server 收候选窗口。
    pub(crate) fn end_composing(&self) {
        self.composing.set(false);
        self.text_box.set(false);
        self.syllable_jump_mask.set(0);
        self.context_reported.set(false);
        self.translating.set(false);
        // 失焦 / 断线 / 应用终止组句：这段的位置与补报都已无意义。
        self.anchor.set(None);
        self.reset_anchor_retry();
        self.candidate_list.end();
        self.hide_remote_candidates();
        self.hide_candidates();
        crate::com::service::on_composing_keys_changed();
    }

    /// 记下刚交给应用的上屏字数（上限 64），让组句外紧随的空格 / 回车 / 退格 / Shift 大写同步给 Server。
    pub(crate) fn note_committed(&self, text: &str) {
        let added = text.chars().count();
        if added > 0 {
            let next = self.recent_commit_chars.get().saturating_add(added).min(64);
            self.recent_commit_chars.set(next);
            self.after_digit
                .set(text.ends_with(|c: char| c.is_ascii_digit()));
        }
    }

    /// 最近交给应用的最后一个字是数字，之后还没敲过空格、回车或挪过光标。
    pub(crate) fn after_digit(&self) -> bool {
        self.after_digit.get()
    }

    pub(crate) fn has_recent_commits(&self) -> bool {
        self.recent_commit_chars.get() > 0
    }

    /// 组句外退格了一格：扣减一次，归零后长按退格不再发 IPC。
    pub(crate) fn note_passthrough_backspace(&self) {
        self.recent_commit_chars
            .set(self.recent_commit_chars.get().saturating_sub(1));
    }

    /// 组句外敲了空格 / 回车 / Shift 大写，已把上下文断开同步给 Server，后续连按不再发 IPC。
    pub(crate) fn clear_recent_commits(&self) {
        self.recent_commit_chars.set(0);
        self.after_digit.set(false);
    }

    /// 清掉一切本地组句状态，不碰文档。
    pub(crate) fn reset(&self) {
        self.set_composition(None);
        self.set_preedit("");
        self.set_last_context(None);
        self.clear_recent_commits();
        self.recent_injected_lefts.borrow_mut().clear();
        self.clear_pair_insert();
        self.end_composing();
    }

    /// 组句被应用强行终止：本地清掉，并记下 Server 的缓冲还没清。
    pub(super) fn terminated(&self) {
        self.reset();
        self.server_stale.set(true);
    }
}

/// 协议里的屏幕矩形换成 Win32 矩形（进程内候选窗摆位用）。
fn rect(anchor: ScreenRect) -> windows::Win32::Foundation::RECT {
    windows::Win32::Foundation::RECT {
        left: anchor.left,
        top: anchor.top,
        right: anchor.right,
        bottom: anchor.bottom,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use qingjian_platform::protocol::ScreenRect;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::Win32::UI::TextServices::{CLSID_TF_ThreadMgr, ITfContext, ITfThreadMgr};

    use super::{RECENT_INJECTED_LEFT_TTL, RecentLefts, Shared};

    #[test]
    fn recent_injected_lefts_consume_in_order_and_expire() {
        let mut recent = RecentLefts::default();
        let start = Instant::now();
        recent.record(2, start);

        assert!(recent.take(start + Duration::from_millis(20)));
        assert!(recent.take(start + Duration::from_millis(40)));
        assert!(!recent.take(start + Duration::from_millis(60)));

        recent.record(1, start);
        assert!(!recent.take(start + RECENT_INJECTED_LEFT_TTL + Duration::from_millis(1)));
    }

    fn two_contexts() -> (ITfThreadMgr, Rc<Shared>, ITfContext, ITfContext) {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let thread_mgr: ITfThreadMgr =
            unsafe { CoCreateInstance(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let tid = unsafe { thread_mgr.Activate() }.unwrap();
        let document = unsafe { thread_mgr.CreateDocumentMgr() }.unwrap();
        let make = || {
            let (mut context, mut cookie) = (None, 0);
            unsafe { document.CreateContext(tid, 0, None, &mut context, &mut cookie) }.unwrap();
            context.unwrap()
        };
        let a = make();
        let b = make();
        let shared = Shared::new(Rc::new(RefCell::new(None)));
        (thread_mgr, shared, a, b)
    }

    #[test]
    fn context_switch_invalidates_old_context_and_clears_anchor() {
        let (thread_mgr, shared, a, b) = two_contexts();
        shared.set_last_context(Some(a.clone()));
        shared.set_private(true);
        shared.set_anchor(Some(ScreenRect {
            left: 10,
            top: 20,
            right: 30,
            bottom: 40,
        }));
        shared.set_anchor_retry(true);
        assert!(shared.is_current_context(&a));
        assert!(!shared.is_current_context(&b));

        shared.set_last_context(Some(b.clone()));
        assert!(shared.is_current_context(&b));
        assert!(!shared.is_current_context(&a));
        assert_eq!(shared.anchor(), None);
        assert!(!shared.anchor_retry());
        assert!(!shared.is_private());
        unsafe {
            let _ = thread_mgr.Deactivate();
        }
    }

    #[test]
    fn end_composing_clears_pending_candidate_state() {
        let shared = Shared::new(Rc::new(RefCell::new(None)));
        shared.set_composing(true);
        shared.set_translating(true);
        shared.set_anchor(Some(ScreenRect {
            left: 1,
            top: 2,
            right: 3,
            bottom: 4,
        }));
        shared.set_anchor_retry(true);
        shared.end_composing();
        assert!(!shared.composing());
        assert!(!shared.translating());
        assert_eq!(shared.anchor(), None);
        assert!(!shared.anchor_retry());
    }
}
