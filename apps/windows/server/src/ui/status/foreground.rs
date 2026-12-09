//! 前台窗口切换监测：状态条显示期间监听 `EVENT_SYSTEM_FOREGROUND`（同时由全屏定时器的每秒检查兜底），
//! 切到非本进程窗口后跑两阶段宽限确认（先静置避开旧窗退出前的滞后 IPC 包，再观察一个完整 TSF 轮询窗口），
//! 期间若未收到任何青简 DLL 活跃信号（`SyncMode` / `ModeChanged` / `Key` / `Poll`），通知 Router 收起状态条。
//!
//! 只靠 `ImeSwitched` 不够：新前台没加载青简（用青简的应用退出、按窗口独立设了别的输入法、全屏游戏退出落到
//! 别的窗口）时它的线程没挂青简的 `ProfileSink`，切换通知发不过来。

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetWindowThreadProcessId, KillTimer, SetTimer,
    WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::dispatch::StatusEvent;
use crate::ui::StatusEvents;

/// 前台切换宽限确认定时器编号（与 `fullscreen::TIMER_ID = 1` 错开）。
pub(super) const GRACE_TIMER_ID: usize = 2;

/// 第一阶段（静置）：吸收旧窗口退出 / 失焦瞬间在管道里排队的最后一条滞后 `SyncMode`。
const SETTLE_MS: u32 = 300;

/// 第二阶段（确认）：超过两倍 TSF `PollTimer` 模式同步间隔（320 ms），保证正常切到青简窗口零误杀、零闪烁。
const VERIFY_MS: u32 = 650;

#[derive(Clone, Copy, PartialEq, Eq)]
enum GracePhase {
    Idle,
    Settling,
    Verifying(u64),
}

/// UI 线程上的 `EVENT_SYSTEM_FOREGROUND` 钩子句柄，析构时自动摘除。
pub(super) struct ForegroundHook {
    hook: HWINEVENTHOOK,
}

impl ForegroundHook {
    pub(super) fn install() -> Self {
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        if hook.is_invalid() {
            tracing::warn!(
                "EVENT_SYSTEM_FOREGROUND hook failed, falling back to the 1 s fullscreen timer check"
            );
        }
        Self { hook }
    }
}

impl Drop for ForegroundHook {
    fn drop(&mut self) {
        if !self.hook.is_invalid() {
            let _ = unsafe { UnhookWinEvent(self.hook) };
        }
    }
}

/// 单个状态条窗口的前台切换宽限状态，随 [`super::placement::Placement`] 存活在 UI 线程。
pub(super) struct ForegroundWatch {
    hwnd: HWND,
    active: Cell<bool>,
    last_foreground: Cell<isize>,
    phase: Cell<GracePhase>,
    ime_activity: Arc<AtomicU64>,
}

impl ForegroundWatch {
    pub(super) fn new(hwnd: HWND, ime_activity: Arc<AtomicU64>) -> Self {
        Self {
            hwnd,
            active: Cell::new(false),
            last_foreground: Cell::new(0),
            phase: Cell::new(GracePhase::Idle),
            ime_activity,
        }
    }

    /// 状态条被 Router 要求显示：记录当前外部前台，清除残留宽限计时。
    pub(super) fn on_show(&self) {
        self.active.set(true);
        self.cancel_grace();
        let fg = unsafe { GetForegroundWindow() };
        if fg.is_invalid() || !is_own_process(fg) {
            self.last_foreground.set(fg.0 as isize);
        }
    }

    /// 状态条被 Router 要求收起：停表并回到空闲。
    pub(super) fn on_hide(&self) {
        self.active.set(false);
        self.cancel_grace();
    }

    /// 是否正处于切窗宽限期内：全屏退出后在宽限期确认前暂不把状态条弹回屏幕，避免「闪一下再收」。
    pub(super) fn awaiting_confirm(&self) -> bool {
        !matches!(self.phase.get(), GracePhase::Idle)
    }

    /// 前台窗口变了：忽略本 Server 进程窗口，对外部窗口重启两阶段宽限确认。
    pub(super) fn on_foreground_changed(&self, new_fg: HWND) {
        if !self.active.get() {
            return;
        }
        if !new_fg.is_invalid() && is_own_process(new_fg) {
            return;
        }
        self.last_foreground.set(new_fg.0 as isize);
        self.phase.set(GracePhase::Settling);
        unsafe { SetTimer(Some(self.hwnd), GRACE_TIMER_ID, SETTLE_MS, None) };
    }

    /// 全屏定时器每秒顺手兜底：万一某个全屏进程退出时没收到 `EVENT_SYSTEM_FOREGROUND`，发现前台句柄变了也能补触发。
    pub(super) fn poll_foreground_fallback(&self) {
        if !self.active.get() {
            return;
        }
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_invalid() && is_own_process(fg) {
            return;
        }
        if fg.0 as isize != self.last_foreground.get() {
            self.on_foreground_changed(fg);
        }
    }

    /// 宽限定时器到期：第一阶段结束进入快照确认，第二阶段结束比对活跃序号。
    /// 返回 `true` 表示确认新前台确实有青简活跃（调用方可按需解除全屏暂隐）。
    pub(super) fn on_grace_timer(&self, events: &StatusEvents) -> bool {
        let _ = unsafe { KillTimer(Some(self.hwnd), GRACE_TIMER_ID) };
        if !self.active.get() {
            self.phase.set(GracePhase::Idle);
            return false;
        }
        // 宽限期内用户打开了本 Server 进程的菜单或弹窗，不误收；菜单关掉后前台切回外部窗会再次触发钩子。
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_invalid() && is_own_process(fg) {
            self.phase.set(GracePhase::Idle);
            return false;
        }
        match self.phase.get() {
            GracePhase::Settling => {
                let snapshot = self.ime_activity.load(Ordering::Acquire);
                self.phase.set(GracePhase::Verifying(snapshot));
                unsafe { SetTimer(Some(self.hwnd), GRACE_TIMER_ID, VERIFY_MS, None) };
                false
            }
            GracePhase::Verifying(expected) => {
                self.phase.set(GracePhase::Idle);
                let current = self.ime_activity.load(Ordering::Acquire);
                if current == expected {
                    events(StatusEvent::ForegroundInactive {
                        observed_activity: expected,
                    });
                    false
                } else {
                    true
                }
            }
            GracePhase::Idle => false,
        }
    }

    fn cancel_grace(&self) {
        self.phase.set(GracePhase::Idle);
        let _ = unsafe { KillTimer(Some(self.hwnd), GRACE_TIMER_ID) };
    }
}

fn is_own_process(hwnd: HWND) -> bool {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid != 0 && pid == unsafe { GetCurrentProcessId() }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_SYSTEM_FOREGROUND {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        super::notify_foreground_changed(hwnd);
    }));
}
