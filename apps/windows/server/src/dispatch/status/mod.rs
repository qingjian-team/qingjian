//! 中英模式与悬浮状态条：模式由 Server 统一管理，DLL 切了用 `ModeChanged` 报来，激活 / 获焦 / 轮询时用
//! `SyncMode` 取走（取的同时说明青简是当前输入法，状态条显示）；切成别的输入法时 DLL 发 `ImeSwitched` 收起，
//! 前台切到未加载青简的窗口或全屏应用退出落回非青简窗口时，UI 线程宽限确认后发 `ForegroundInactive` 收起。
//! 状态条上的点击经 [`StatusEvent`] 回到这里：
//! 切模式改当前应用或全局模式，各 DLL 下一拍取走；切标点 / 拖动写回配置文件（热加载会再读回来）。

mod event;
mod indicator_menu;
mod sink;
mod view;

use qingjian_core::TraditionalVariant;
use qingjian_platform::protocol::{IndicatorCommand, SessionId};
use qingjian_platform::{Config, Scheme};
use qingjian_render::StatusMode;

pub use self::event::StatusEvent;
pub use self::indicator_menu::IndicatorMenu;
pub use self::sink::{NoopStatusSink, StatusSink};
pub use self::view::StatusView;
use super::Router;

impl Router {
    /// 记录一次来自前台青简 DLL 的活跃消息，递增序号并同步给 UI 线程。
    pub(super) fn note_ime_activity(&mut self) {
        self.ime_activity_seq = self.ime_activity_seq.wrapping_add(1);
        self.status.note_ime_activity(self.ime_activity_seq);
    }

    /// DLL 那边用户切了模式：记入当前应用或全局模式。内置英文模式关着时不收英文。
    pub(super) fn handle_mode_changed(
        &mut self,
        session: SessionId,
        english: bool,
        vietnamese: bool,
    ) {
        self.mode_session = Some(session);
        self.english = english && self.config.english_mode;
        self.vietnamese_mode = vietnamese && !self.english;
        self.remember_mode();
        self.note_ime_activity();
        self.ime_active = true;
        self.reconcile_status();
    }

    /// 有 DLL 来取模式：青简是当前输入法。
    pub(super) fn handle_ime_active(&mut self) {
        self.note_ime_activity();
        if !self.config.english_mode {
            self.english = false;
        }
        if !self.ime_active {
            self.ime_active = true;
            self.reconcile_status();
        }
    }

    pub(super) fn handle_ime_switched(&mut self) {
        self.ime_active = false;
        self.reconcile_status();
    }

    /// 状态条与任务栏右键菜单上的操作。
    pub fn handle_status_event(&mut self, event: StatusEvent) {
        match event {
            StatusEvent::ToggleMode => {
                // 关掉内置英文模式后这一格不切模式：DLL 那边也会拦（配置改了没切走再切回时两边都挡住）
                if !self.config.english_mode {
                    tracing::debug!("built-in English mode disabled, ignoring mode toggle");
                    return;
                }
                self.english = !self.english;
                self.vietnamese_mode = false;
                self.remember_mode();
                tracing::debug!(english = self.english, "status bar toggled input mode");
            }
            StatusEvent::SetMode { english } => {
                if english && !self.config.english_mode {
                    tracing::debug!("built-in English mode disabled, ignoring English selection");
                    return;
                }
                if self.english != english || self.vietnamese_mode {
                    self.english = english;
                    self.vietnamese_mode = false;
                    self.remember_mode();
                    tracing::debug!(english, "indicator menu set input mode");
                }
            }
            StatusEvent::TogglePunctuation => {
                // 中英各记一份，切的是当前模式那份；还没报过模式时按中文算。
                let english = self.english;
                let full_width = !self.full_width_for(english);
                let key = if english {
                    self.config.english_full_width = full_width;
                    "english_full_width_punctuation"
                } else {
                    self.config.full_width = full_width;
                    "full_width_punctuation"
                };
                tracing::debug!(english, full_width, "toggled full-width punctuation");
                self.persist("general", key, full_width);
            }
            StatusEvent::ToggleStatusBar => {
                self.config.status_enabled = !self.config.status_enabled;
                self.persist("status_bar", "enabled", self.config.status_enabled);
            }
            StatusEvent::OpenSymbolPanel => {
                tracing::debug!("opening symbol panel from status/menu");
                self.open_panel_for(self.mode_session);
            }
            StatusEvent::OpenSettings => {
                self.status.open_settings();
                return;
            }
            StatusEvent::OpenLegacySettings => {
                self.status.open_legacy_settings();
                return;
            }
            StatusEvent::OpenDownload => {
                self.status.open_download();
                return;
            }
            StatusEvent::Moved(x, y) => {
                self.config.status_pos = Some((x, y));
                self.persist("status_bar", "x", i64::from(x));
                self.persist("status_bar", "y", i64::from(y));
            }
            StatusEvent::ForegroundInactive { observed_activity } => {
                if self.ime_active && self.ime_activity_seq == observed_activity {
                    tracing::debug!(
                        observed_activity,
                        "no IME activity after foreground change, hiding status bar"
                    );
                    self.ime_active = false;
                    self.reconcile_status();
                }
                return;
            }
        }
        self.reconcile_status();
    }

    /// 任务栏图标右键菜单：标点与悬浮条的开关写回配置文件（热加载会再读回来），设置程序交给 UI 起。
    pub(super) fn handle_indicator(&mut self, command: IndicatorCommand) {
        match command {
            IndicatorCommand::TogglePunctuation => {
                self.handle_status_event(StatusEvent::TogglePunctuation);
            }
            IndicatorCommand::ToggleStatusBar => {
                self.handle_status_event(StatusEvent::ToggleStatusBar);
            }
            IndicatorCommand::OpenSettings => self.status.open_settings(),
            IndicatorCommand::OpenLegacySettings => self.status.open_legacy_settings(),
            IndicatorCommand::OpenDownload => self.status.open_download(),
            IndicatorCommand::OpenSymbolPanel => self.open_panel_for(self.mode_session),
            IndicatorCommand::ShowMenu { x, y } => {
                let english = self.english && self.config.english_mode;
                self.status.show_indicator_menu(IndicatorMenu {
                    point: (x, y),
                    english,
                    english_enabled: self.config.english_mode,
                    full_width: self.full_width_for(english),
                    status_bar: self.config.status_enabled,
                    update_available: self.update_available(),
                });
            }
        }
    }

    /// 快捷键在简体与上次用的繁体之间切换输出字形，沿用 Core 转换并保留当前组句。
    /// 切到简体时把切走前那一档记进 `last_traditional`，下次切回去还是它。
    pub(super) fn toggle_traditional(&mut self) {
        let current = self.engine.traditional();
        let next = if current == TraditionalVariant::Off {
            self.config.last_traditional
        } else {
            self.config.last_traditional = current;
            self.persist("general", "last_traditional", current.key());
            TraditionalVariant::Off
        };
        self.config.traditional = next != TraditionalVariant::Off;
        self.engine.set_traditional(next);
        self.persist("general", "traditional_variant", next.key());
        tracing::debug!(traditional = next.key(), "切换简繁输出");
    }

    /// 写回配置文件一个键；没有配置路径（测试）就只改内存。
    fn persist(&self, section: &str, key: &str, value: impl Into<toml_edit::Value>) {
        let Some(path) = self.config_path() else {
            return;
        };
        if let Err(error) = Config::set_value(path, section, key, value) {
            tracing::warn!(%error, section, key, "写回配置失败");
        }
    }

    /// 当前模式下标点转不转全角：中英各一份配置。
    pub(super) fn full_width_for(&self, english: bool) -> bool {
        if english {
            self.config.english_full_width
        } else {
            self.config.full_width
        }
    }

    /// 状态条模式格表示的状态。越南语与英文先看，注音只在中文时算。
    fn status_mode(&self) -> StatusMode {
        if self.vietnamese_mode {
            StatusMode::Vietnamese
        } else if self.english {
            StatusMode::English
        } else if self.config.scheme == Scheme::Zhuyin {
            StatusMode::Zhuyin
        } else {
            StatusMode::Chinese
        }
    }

    /// 开着且青简在前台就显示，否则收起。热加载后也调一次。
    pub(super) fn reconcile_status(&mut self) {
        match self.ime_active.then_some(self.english) {
            Some(english) if self.config.status_enabled => {
                self.status.show_status(StatusView {
                    english,
                    status: self.status_mode(),
                    full_width: self.full_width_for(english),
                    appearance: self.config.appearance,
                    anchor: self.config.status_pos,
                    size: self.config.status_size,
                    mode: self.input_mode(),
                });
            }
            _ => self.status.hide_status(),
        }
    }
}
