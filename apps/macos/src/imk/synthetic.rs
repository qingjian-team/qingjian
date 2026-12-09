//! 通过 CoreGraphics 向当前会话投递合成按键（#928 成对符号的光标回退、跳过右半边与空对退格双删）。
//!
//! macOS 的 `IMKTextInput` 没有设置光标位置的接口，且微信、终端等客户端会忽略 `insertText:` 的
//! `replacementRange`，因此统一由 `CGEventPost` 发方向键 / Forward Delete。
//! 投递需要系统的「辅助功能 / 发送事件」权限（`CGPreflightPostEventAccess`）；未授权时绝不补全右半边。

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::time::{Duration, Instant};

/// macOS 虚拟键码：左方向键（`kVK_LeftArrow`）。
pub const KEY_LEFT: u16 = 123;

/// macOS 虚拟键码：右方向键（`kVK_RightArrow`）。
pub const KEY_RIGHT: u16 = 124;

/// macOS 虚拟键码：向前删除（`kVK_ForwardDelete`，即 `Fn + Delete`）。
pub const KEY_FORWARD_DELETE: u16 = 117;

/// `kCGEventSourceStatePrivate`：独立事件源，不继承物理键盘当前按住的 `Shift` 等修饰键。
const EVENT_SOURCE_STATE_PRIVATE: i32 = -1;

/// `kCGSessionEventTap`：投到当前登录会话事件流，保留清空后的修饰键标志（避免 `Shift + ←` 变成选区）。
const SESSION_EVENT_TAP: u32 = 1;

/// `kCGEventSourceUserData`：给合成事件打的标记字段编号。
const FIELD_SOURCE_USER_DATA: u32 = 42;

/// 自发合成事件的标记值（`"QJPAIR"`），辅助区分自发事件与用户按键。
const SYNTHETIC_TAG: i64 = 0x514A_5041_4952;

/// 预期自发按键回流进 `handleEvent:` 的最长等待时间；超时自动过期，避免误放行用户后续按键。
const PENDING_TTL: Duration = Duration::from_millis(250);

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGEventSourceCreate(state_id: i32) -> *mut c_void;
    fn CGEventCreateKeyboardEvent(
        source: *mut c_void,
        virtual_key: u16,
        key_down: bool,
    ) -> *mut c_void;
    fn CGEventSetFlags(event: *mut c_void, flags: u64);
    fn CGEventSetIntegerValueField(event: *mut c_void, field: u32, value: i64);
    fn CGEventPost(tap: u32, event: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        num_values: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *const c_void;
    fn CFRelease(cf: *const c_void);
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: *const c_void;
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}

#[derive(Default)]
struct PendingKeys {
    entries: VecDeque<(u16, Instant)>,
    /// 近期投递过的 `KEY_LEFT` 过期时间；即使回流已被 `take` 消费，宿主应用异步处理完光标退回仍可能需要几十毫秒，
    /// 快速连敲 `（）` 时用它避免 `surrounding_text` 还没看到光标左移而误重插右半边。
    recent_lefts: VecDeque<Instant>,
}

impl PendingKeys {
    fn record(&mut self, key_code: u16, now: Instant) {
        self.prune(now);
        let deadline = now + PENDING_TTL;
        self.entries.push_back((key_code, deadline));
        if key_code == KEY_LEFT {
            self.recent_lefts.push_back(deadline);
        }
    }

    fn take(&mut self, key_code: u16, now: Instant) -> bool {
        self.prune(now);
        let Some(pos) = self.entries.iter().position(|(code, _)| *code == key_code) else {
            return false;
        };
        self.entries.remove(pos);
        true
    }

    fn take_recent_left(&mut self, now: Instant) -> bool {
        self.prune(now);
        self.recent_lefts.pop_front().is_some()
    }

    fn prune(&mut self, now: Instant) {
        while self
            .entries
            .front()
            .is_some_and(|(_, deadline)| now > *deadline)
        {
            self.entries.pop_front();
        }
        while self
            .recent_lefts
            .front()
            .is_some_and(|deadline| now > *deadline)
        {
            self.recent_lefts.pop_front();
        }
    }
}

thread_local! {
    /// 刚投递出去、即将经宿主应用回流到 `handleEvent:` 的自发按键队列（IMK 全在主线程）。
    static PENDING: RefCell<PendingKeys> = RefCell::new(PendingKeys::default());
}

/// 当前进程是否已有向会话投递合成按键的权限（系统「辅助功能」）。
/// 优先查 `AXIsProcessTrusted()`：`CGPreflightPostEventAccess()` 在 macOS 上会按进程缓存首次结果，
/// 用户勾选辅助功能后不重启输入法进程仍可能返回旧的 `false`。
pub fn has_access() -> bool {
    // SAFETY: 无参数查询，纯只读。
    unsafe { AXIsProcessTrusted() || CGPreflightPostEventAccess() }
}

/// 向系统申请「辅助功能」权限并弹出系统引导对话框。
/// 后台输入法进程调 `CGRequestPostEventAccess` 在现代 macOS 上常静默返回不弹窗，
/// 改走 `AXIsProcessTrustedWithOptions({ kAXTrustedCheckOptionPrompt: true })` 才会弹出带「打开系统设置」的系统框。
pub fn request_access() -> bool {
    // SAFETY: 传入静态 CF 键/值指针构造单元素字典，并在返回后立即 CFRelease。
    unsafe {
        let key = kAXTrustedCheckOptionPrompt;
        let value = kCFBooleanTrue;
        let options = CFDictionaryCreate(
            std::ptr::null(),
            &key,
            &value,
            1,
            &kCFTypeDictionaryKeyCallBacks,
            &kCFTypeDictionaryValueCallBacks,
        );
        let ax_trusted = AXIsProcessTrustedWithOptions(options);
        if !options.is_null() {
            CFRelease(options);
        }
        let post_event = if ax_trusted {
            true
        } else {
            // 同步补登记一次 PostEvent 记录，确保设置页里能直接看到青简条目。
            CGRequestPostEventAccess()
        };
        tracing::info!(
            ax_trusted,
            post_event,
            "requested macOS Accessibility access for paired punctuation"
        );
        ax_trusted || post_event
    }
}

/// 向当前登录会话投递一次无修饰键的按下与抬起；没权限返回 `false`。
pub fn post_key(key_code: u16) -> bool {
    if !has_access() {
        return false;
    }
    // SAFETY: CoreGraphics 创建的 CF 对象在函数末尾成对释放；flags 清零避免按住 Shift 时变成选区。
    unsafe {
        let source = CGEventSourceCreate(EVENT_SOURCE_STATE_PRIVATE);
        let down = CGEventCreateKeyboardEvent(source, key_code, true);
        let up = CGEventCreateKeyboardEvent(source, key_code, false);
        let ok = !down.is_null() && !up.is_null();
        if ok {
            CGEventSetFlags(down, 0);
            CGEventSetFlags(up, 0);
            CGEventSetIntegerValueField(down, FIELD_SOURCE_USER_DATA, SYNTHETIC_TAG);
            CGEventSetIntegerValueField(up, FIELD_SOURCE_USER_DATA, SYNTHETIC_TAG);
            PENDING.with(|pending| pending.borrow_mut().record(key_code, Instant::now()));
            CGEventPost(SESSION_EVENT_TAP, down);
            CGEventPost(SESSION_EVENT_TAP, up);
        }
        if !down.is_null() {
            CFRelease(down);
        }
        if !up.is_null() {
            CFRelease(up);
        }
        if !source.is_null() {
            CFRelease(source);
        }
        ok
    }
}

/// 若这个键码匹配刚刚由本进程投递的合成按键，消费这条记录并返回 `true`（调用方应直接放行给宿主，不动配对栈）。
pub fn take_pending_key(key_code: u16) -> bool {
    PENDING.with(|pending| pending.borrow_mut().take(key_code, Instant::now()))
}

/// 刚刚（[`PENDING_TTL`] 内）是否投递过回退光标的 `KEY_LEFT`；命中时消费一次记录，供快速连敲右半边跳过用。
pub fn take_recent_left() -> bool {
    PENDING.with(|pending| pending.borrow_mut().take_recent_left(Instant::now()))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{KEY_FORWARD_DELETE, KEY_LEFT, PENDING_TTL, PendingKeys};

    #[test]
    fn matches_and_consumes_recorded_synthetic_keys() {
        let mut pending = PendingKeys::default();
        let start = Instant::now();
        pending.record(KEY_LEFT, start);
        pending.record(KEY_FORWARD_DELETE, start);

        assert!(!pending.take(51, start + Duration::from_millis(5)));
        assert!(pending.take(KEY_LEFT, start + Duration::from_millis(10)));
        assert!(!pending.take(KEY_LEFT, start + Duration::from_millis(15)));
        assert!(pending.take(KEY_FORWARD_DELETE, start + Duration::from_millis(20)));
    }

    #[test]
    fn expires_unseen_synthetic_keys_after_ttl() {
        let mut pending = PendingKeys::default();
        let start = Instant::now();
        pending.record(KEY_LEFT, start);

        assert!(!pending.take(KEY_LEFT, start + PENDING_TTL + Duration::from_millis(1)));
        assert!(!pending.take_recent_left(start + PENDING_TTL + Duration::from_millis(1)));
    }

    #[test]
    fn recent_left_survives_passthrough_take_until_consumed_or_expired() {
        let mut pending = PendingKeys::default();
        let start = Instant::now();
        pending.record(KEY_LEFT, start);
        pending.record(KEY_LEFT, start + Duration::from_millis(5));

        // 即使合成左键已被 IMK 放行消费，短窗口内仍保留计数以抵消快速连敲右半边
        assert!(pending.take(KEY_LEFT, start + Duration::from_millis(10)));
        assert!(pending.take_recent_left(start + Duration::from_millis(20)));
        assert!(pending.take_recent_left(start + Duration::from_millis(25)));
        assert!(!pending.take_recent_left(start + Duration::from_millis(30)));
    }
}
