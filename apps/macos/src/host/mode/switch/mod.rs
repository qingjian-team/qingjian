//! 单击 Shift 切换中 / 英（配置 `[shortcut] switch_mode` 勾了 shift 时）。
//!
//! 边沿从修饰键事件来：控制器在 `recognizedEvents:` 里声明了 flagsChanged
//! （缺省只回 `NSKeyDownMask`，不声明就一个修饰键事件都收不到，Shift 的按下 / 抬起只能靠轮询采样，
//! 而采样在「按下与抬起落在同一拍之间」时会把整次点击漏掉），拿到精确边沿后在这里判定
//! 「按下到抬起之间没有别的键插进来」= 一次单击。规则与 Windows 的 `com/key/tap.rs` 相同，但那边能看到
//! 被系统热键吃掉的键并作废这次单击，macOS 看不到（系统热键不进 `handleEvent:`），
//! 所以「按住 Shift 按了系统快捷键再松开」会被误判成一次单击。
//! 勾上之后中英由本模块决定，Caps Lock 退化成只管大小写。

use std::collections::HashMap;
use std::time::{Duration, Instant};

mod host;
#[cfg(test)]
mod tests;

/// 只用单击 Shift 时沿用原来的防抖窗口；开了双击 Shift 后缩短，免得吞掉第二次按下。
const SINGLE_TAP_COOLDOWN: Duration = Duration::from_millis(150);

const DOUBLE_TAP_COOLDOWN: Duration = Duration::from_millis(50);

/// 按住超过这么久再松开不算单击：鼠标事件不进 IMK 会话，按住 Shift 拖选文字时没有别的键能作废这次单击。
const TAP_WINDOW: Duration = Duration::from_millis(300);

/// 两次完整的 Shift 单击落在这个窗口内，切换英文 / 第三输入法；超时才落实单击。
const DOUBLE_TAP_WINDOW: Duration = Duration::from_millis(400);

/// 左右两个 Shift 的键码。只有 Shift 自己不算「插进来的别的键」：按下它本来就是这次单击的一部分；
/// 别的修饰键（Cmd / Ctrl / Option / Caps Lock）按下一律作废，与 Windows 的 `tap_key` 同口径。
pub fn is_shift_key(key_code: u16) -> bool {
    matches!(key_code, 56 | 60)
}

/// 单个应用记住的输入模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AppMode {
    english: bool,
    vietnamese: bool,
}

fn normalize_app(bundle: Option<&str>) -> Option<String> {
    bundle
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_lowercase)
}

/// 单击 Shift 的判定与它切出来的持久英文模式。
#[derive(Default)]
pub struct ModeSwitch {
    /// 配置里勾了「单击 Shift」（`[shortcut] switch_mode` 含 shift）且没关掉英文模式。
    enabled: bool,

    /// 配置关掉了英文模式（`[general] english_mode = false`）：固定中文，Caps Lock 也不再切到英文。
    english_off: bool,

    /// Shift 按下之后还没有别的键插进来时，按下的时刻；抬起时没超过 [`TAP_WINDOW`] 就算一次单击。
    pending: Option<Instant>,

    /// 上次切换的时刻，防抖窗口内的 Shift 边沿当抖动丢掉：只开单击 Shift 时用
    /// [`SINGLE_TAP_COOLDOWN`]，配置双击 Shift 时用更短的 [`DOUBLE_TAP_COOLDOWN`]。
    toggled_at: Option<Instant>,

    /// 单击 Shift 切出来的持久英文模式；`enabled` 为假时无意义（`apply_policy` 停用时会清零）。
    english: bool,

    /// 配置了双击 Shift 的第三输入法。
    third_enabled: bool,

    /// 当前处在第三输入法（越南语）。
    vietnamese: bool,

    /// 中文单击 Shift 返回的上次外文；false 英文，true 越南语。
    last_foreign_vietnamese: bool,

    /// 第一下完整 Shift 单击等待第二下；超时后才落实成单击，避免双击时先闪一次中间状态。
    pending_tap: Option<Instant>,

    /// 是否已经套用过一次配置策略；用于首次初始化 `default_english`，后续无关配置热加载不重置当前模式。
    policy_applied: bool,

    /// 启动时（以及开启按应用记忆时无记录的新应用）默认英文（仅在勾了「单击 Shift」时生效）。
    default_english: bool,

    /// 按应用 bundle identifier 记住中英（及第三输入法）状态（仅在勾了「单击 Shift」且本次进程运行期间有效）。
    remember_per_app: bool,

    /// 当前激活应用的规范化（小写）bundle identifier；未知宿主为 `None`。
    /// 与 Windows 退回按会话隔离记忆不同，macOS 没有等价会话记忆表，未知宿主回退默认模式且不落入记忆表。
    active_app: Option<String>,

    /// 按小写 bundle identifier 记住的输入模式。
    app_modes: HashMap<String, AppMode>,
}

impl ModeSwitch {
    /// 配置里勾了「单击 Shift」。
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// 单击 Shift 切出来的英文模式。
    pub fn english(&self) -> bool {
        self.english
    }

    pub fn vietnamese(&self) -> bool {
        self.vietnamese
    }

    pub fn english_off(&self) -> bool {
        self.english_off
    }

    pub fn set_third_enabled(&mut self, enabled: bool) {
        self.third_enabled = enabled;
        if !enabled {
            self.vietnamese = false;
            self.pending_tap = None;
            for mode in self.app_modes.values_mut() {
                mode.vietnamese = false;
            }
        }
    }

    /// 套用中英切换与记忆策略；只有策略字段真正变化（或首次初始化）才重置当前与已记住的状态。
    pub fn apply_policy(
        &mut self,
        enabled: bool,
        english_off: bool,
        default_english: bool,
        remember_per_app: bool,
    ) {
        if self.policy_applied
            && self.enabled == enabled
            && self.english_off == english_off
            && self.default_english == default_english
            && self.remember_per_app == remember_per_app
        {
            return;
        }
        let was_enabled = self.enabled;
        self.policy_applied = true;
        self.enabled = enabled;
        self.english_off = english_off;
        self.default_english = default_english;
        self.remember_per_app = remember_per_app;
        self.app_modes.clear();
        self.pending_tap = None;
        if enabled {
            self.english = default_english;
            self.vietnamese = false;
            self.last_foreign_vietnamese = false;
            if remember_per_app && let Some(app) = self.active_app.clone() {
                self.app_modes.insert(
                    app,
                    AppMode {
                        english: self.english,
                        vietnamese: false,
                    },
                );
            }
        } else {
            self.english = false;
            // 仅开双击 Shift（`enabled` 原本就是 false 且 `third_enabled = true`、`english_off = false`）时，
            // 无关策略字段变化不打断当前越南语模式；其余停用路径统一退出越南语。
            if was_enabled || english_off || !self.third_enabled {
                self.vietnamese = false;
                self.last_foreign_vietnamese = false;
            }
        }
    }

    /// 切换到指定应用：开启「单击 Shift」与「按应用记住中英模式」时恢复该应用上次状态（无记录用默认模式）。
    /// 未知宿主（`None` 或空串）有意不写入记忆表，直接回退默认模式，避免污染已知应用的记忆。
    /// 返回模式是否发生变化。
    pub fn activate_app(&mut self, bundle: Option<&str>) -> bool {
        let next_app = normalize_app(bundle);
        if self.active_app != next_app {
            // 切到别的应用时作废上一应用未抬起或待定的 Shift，避免跨应用误触发单击 / 双击。
            self.pending = None;
            self.pending_tap = None;
            self.active_app = next_app.clone();
        }
        if !self.enabled || !self.remember_per_app {
            return false;
        }
        let default_mode = AppMode {
            english: self.default_english,
            vietnamese: false,
        };
        let mut mode = match next_app {
            Some(app) => *self.app_modes.entry(app).or_insert(default_mode),
            None => default_mode,
        };
        if !self.third_enabled {
            mode.vietnamese = false;
        }
        let changed = self.english != mode.english || self.vietnamese != mode.vietnamese;
        self.english = mode.english;
        self.vietnamese = mode.vietnamese;
        changed
    }

    fn remember_current(&mut self) {
        if !self.enabled || !self.remember_per_app {
            return;
        }
        // 未知宿主（`active_app == None`）不落表，避免无 bundle id 的临时客户端覆盖其他应用记录。
        if let Some(app) = self.active_app.clone() {
            self.app_modes.insert(
                app,
                AppMode {
                    english: self.english,
                    vietnamese: self.vietnamese,
                },
            );
        }
    }

    /// 焦点切换 / 停用：忘掉这次还没抬起的 Shift，
    /// 免得「按着 Shift 切走再切回、然后松开」被当成一次单击；不改动已生效的中英 / 越南语状态。
    pub fn reset(&mut self) {
        self.pending = None;
        self.pending_tap = None;
    }

    /// 任一普通按键按下：Shift 按下到抬起之间插了别的键，这次不算单击。
    pub fn note_key(&mut self) {
        self.pending = None;
    }

    pub fn has_pending_tap(&self) -> bool {
        self.pending_tap.is_some()
    }

    /// 400 ms 内没有第二次 Shift：勾了单击 Shift 才落实为“中文 ↔ 上次外文”。
    pub fn resolve_pending(&mut self) -> bool {
        self.resolve_pending_at(Instant::now())
    }

    fn resolve_pending_at(&mut self, now: Instant) -> bool {
        if self.pending.is_some() {
            return false;
        }
        if self
            .pending_tap
            .is_none_or(|at| now.duration_since(at) < DOUBLE_TAP_WINDOW)
        {
            return false;
        }
        self.pending_tap = None;
        if !self.enabled {
            return false;
        }
        self.single_switch();
        true
    }

    fn single_switch(&mut self) {
        if self.english {
            self.last_foreign_vietnamese = false;
            self.english = false;
        } else if self.vietnamese {
            self.last_foreign_vietnamese = true;
            self.vietnamese = false;
        } else if self.last_foreign_vietnamese && self.third_enabled {
            self.vietnamese = true;
        } else {
            self.english = true;
        }
        self.remember_current();
    }

    fn double_switch(&mut self) {
        if self.english {
            self.english = false;
            self.vietnamese = true;
            self.last_foreign_vietnamese = true;
        } else if self.vietnamese {
            self.vietnamese = false;
            self.english = true;
            self.last_foreign_vietnamese = false;
        } else if self.last_foreign_vietnamese {
            self.english = true;
            self.last_foreign_vietnamese = false;
        } else {
            self.vietnamese = true;
            self.last_foreign_vietnamese = true;
        }
        self.remember_current();
    }

    /// 修饰键事件：`key_code` 那次按下（`down`）。构成一次「单击 Shift」返回 `true`。
    pub fn shift_event(&mut self, key_code: u16, down: bool) -> bool {
        self.shift_event_at(key_code, down, Instant::now())
    }

    fn shift_event_at(&mut self, key_code: u16, down: bool, now: Instant) -> bool {
        if !self.enabled && !self.third_enabled {
            return false;
        }
        // 别的修饰键（Cmd / Ctrl / Option / Caps Lock）：这次不算单击
        if !is_shift_key(key_code) {
            self.pending = None;
            return false;
        }
        let cooldown = if self.third_enabled {
            DOUBLE_TAP_COOLDOWN
        } else {
            SINGLE_TAP_COOLDOWN
        };
        if self
            .toggled_at
            .is_some_and(|at| now.duration_since(at) < cooldown)
        {
            self.pending = None;
            return false;
        }
        if down {
            self.pending = Some(now);
            return false;
        }
        let clicked = self
            .pending
            .take()
            .is_some_and(|at| now.duration_since(at) <= TAP_WINDOW);
        if clicked {
            if !self.third_enabled {
                if self.enabled {
                    self.single_switch();
                }
            } else if self
                .pending_tap
                .is_some_and(|at| now.duration_since(at) <= DOUBLE_TAP_WINDOW)
            {
                self.pending_tap = None;
                self.double_switch();
            } else {
                self.pending_tap = Some(now);
            }
            self.toggled_at = Some(now);
        }
        clicked && (!self.third_enabled || self.pending_tap.is_none())
    }
}
