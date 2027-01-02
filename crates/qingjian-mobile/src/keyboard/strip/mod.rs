//! 候选条上的触摸：工具栏、拼音行光标拖动、展开按钮与键盘高度调节手柄。

pub(in crate::keyboard) mod toolbar_drag;

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::gesture::TouchOutcome;
use crate::keyboard::BASE_KEYBOARD_HEIGHT_PT;
use crate::keyboard::MobileKeyboard;
use crate::keyboard::fling::target::FlingTarget;
use crate::keyboard::strip::toolbar_drag::ToolbarDrag;
use crate::keyboard::update_scroll_velocity;
use crate::panel::{
    ActivePanel, CatalogKind, ToolbarAction, expand_button_rect, resize_done_rect,
    toolbar_buttons_for, toolbar_middle_range,
};
use crate::session::ShellCommand;

impl MobileKeyboard {
    pub(in crate::keyboard) fn handle_strip_action_touch(
        &mut self,
        event: TouchEvent,
    ) -> Option<TouchOutcome> {
        let in_strip = self.layout.in_strip(event.y);
        let is_idle = !self.session.is_composing() && self.session.candidates().is_empty();

        // 1) 高度调节手柄模式：优先响应「完成」胶囊按钮（上下拖动由壳层按屏幕 rawY 驱动 `on_resize_drag`）
        if self.resizing
            && let Some(outcome) = self.strip_resize_touch(event, in_strip)
        {
            return Some(outcome);
        }

        match event.phase {
            TouchPhase::Down if in_strip => self.strip_touch_down(event, is_idle),
            TouchPhase::Move if self.strip_button_pointer == Some(event.id) => {
                self.strip_touch_move(event, is_idle)
            }
            TouchPhase::Up if self.strip_button_pointer == Some(event.id) => {
                self.strip_touch_up(event, is_idle)
            }
            TouchPhase::Cancel if self.strip_button_pointer == Some(event.id) => {
                self.strip_button_pointer = None;
                self.preedit_drag = None;
                self.toolbar_drag = None;
                Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                })
            }
            _ => None,
        }
    }

    /// 调整键盘高度时候选条上的触摸：只认「完成」胶囊；`None` 表示不归它管。
    pub(in crate::keyboard) fn strip_resize_touch(
        &mut self,
        event: TouchEvent,
        in_strip: bool,
    ) -> Option<TouchOutcome> {
        let done = resize_done_rect(&self.layout);
        let in_done = event.x >= done.0
            && event.x <= done.0 + done.2
            && event.y >= done.1
            && event.y <= done.1 + done.3;
        match event.phase {
            TouchPhase::Down if in_strip => {
                if in_done {
                    self.strip_button_pointer = Some(event.id);
                    return Some(TouchOutcome {
                        haptic: true,
                        haptic_hold: false,
                        needs_render: false,
                        commands: Vec::new(),
                        next_tick_ms: None,
                    });
                }
                return Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
            TouchPhase::Move if self.strip_button_pointer == Some(event.id) => {
                return Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
            TouchPhase::Up if self.strip_button_pointer == Some(event.id) => {
                self.strip_button_pointer = None;
                let mut needs_render = false;
                if in_done {
                    self.stop_resize();
                    needs_render = true;
                }
                return Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
            TouchPhase::Cancel if self.strip_button_pointer == Some(event.id) => {
                self.strip_button_pointer = None;
                return Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
            _ => {}
        }
        None
    }

    /// 候选条上按下：工具栏、拼音行光标、展开按钮等。
    pub(in crate::keyboard) fn strip_touch_down(
        &mut self,
        event: TouchEvent,
        is_idle: bool,
    ) -> Option<TouchOutcome> {
        if is_idle {
            let (mid_left, mid_right) = toolbar_middle_range(&self.layout);
            let in_mid = event.x >= mid_left && event.x <= mid_right;
            let (buttons, _) = toolbar_buttons_for(
                &self.layout,
                &self.toolbar_tools,
                self.session.traditional(),
                self.toolbar_scroll_px,
            );
            if in_mid && !self.tools_replaced {
                self.toolbar_drag = Some(ToolbarDrag {
                    pointer_id: event.id,
                    start_x: event.x,
                    start_scroll_px: self.toolbar_scroll_px,
                    dragged: false,
                    last_x: event.x,
                    last_ms: event.time_ms,
                    velocity_px_s: 0.0,
                });
                self.strip_button_pointer = Some(event.id);
                return Some(TouchOutcome {
                    haptic: true,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
            if buttons.iter().any(|b| {
                matches!(
                    b.action,
                    ToolbarAction::Functions | ToolbarAction::HideKeyboard
                ) && b.contains(event.x, event.y)
            }) {
                self.strip_button_pointer = Some(event.id);
                return Some(TouchOutcome {
                    haptic: true,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
        } else {
            let (ex, ey, ew, eh) = expand_button_rect(&self.layout);
            if event.x >= ex && event.x <= ex + ew && event.y >= ey && event.y <= ey + eh {
                self.strip_button_pointer = Some(event.id);
                return Some(TouchOutcome {
                    haptic: true,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
            // 组句态按住拼音行：支持点击与左右拖动移光标并逐格轻震
            let preedit_bottom = self.layout.strip_top_px() + self.layout.strip_height_px * 0.34;
            if !self.session.preedit().is_empty() && event.y < preedit_bottom && event.x < ex {
                self.strip_button_pointer = Some(event.id);
                self.preedit_drag = Some((event.id, None));
                return Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render: false,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
        }
        None
    }

    /// 候选条上移动：拖拼音行光标、横滑工具栏。
    pub(in crate::keyboard) fn strip_touch_move(
        &mut self,
        event: TouchEvent,
        is_idle: bool,
    ) -> Option<TouchOutcome> {
        if let Some((pid, last_caret)) = self.preedit_drag
            && pid == event.id
        {
            let idx = self.preedit_char_index_at(event.x);
            if last_caret != Some(idx) {
                self.preedit_drag = Some((pid, Some(idx)));
                let moved = self.session.move_caret(idx);
                if moved {
                    self.candidates_dirty = true;
                }
                return Some(TouchOutcome {
                    haptic: moved,
                    haptic_hold: false,
                    needs_render: moved,
                    commands: Vec::new(),
                    next_tick_ms: None,
                });
            }
            return Some(TouchOutcome {
                haptic: false,
                haptic_hold: false,
                needs_render: false,
                commands: Vec::new(),
                next_tick_ms: None,
            });
        }
        let mut needs_render = false;
        if is_idle
            && let Some(drag) = &mut self.toolbar_drag
            && drag.pointer_id == event.id
        {
            update_scroll_velocity(
                &mut drag.last_x,
                &mut drag.last_ms,
                &mut drag.velocity_px_s,
                event.x,
                event.time_ms,
            );
            let dx = event.x - drag.start_x;
            if dx.abs() >= 6.0 * self.layout.scale {
                drag.dragged = true;
            }
            if drag.dragged {
                let (_, max_scroll) = toolbar_buttons_for(
                    &self.layout,
                    &self.toolbar_tools,
                    self.session.traditional(),
                    self.toolbar_scroll_px,
                );
                let next = (drag.start_scroll_px - dx).clamp(0.0, max_scroll);
                if (next - self.toolbar_scroll_px).abs() >= 0.5 {
                    self.toolbar_scroll_px = next;
                    needs_render = true;
                }
            }
        }
        Some(TouchOutcome {
            haptic: false,
            haptic_hold: false,
            needs_render,
            commands: Vec::new(),
            next_tick_ms: None,
        })
    }

    /// 候选条上抬起：结算拖动或点按。
    pub(in crate::keyboard) fn strip_touch_up(
        &mut self,
        event: TouchEvent,
        is_idle: bool,
    ) -> Option<TouchOutcome> {
        self.strip_button_pointer = None;
        if let Some((pid, last_caret)) = self.preedit_drag.take()
            && pid == event.id
        {
            let mut moved = false;
            if last_caret.is_none() {
                let idx = self.preedit_char_index_at(event.x);
                moved = self.session.move_caret(idx);
                if moved {
                    self.candidates_dirty = true;
                }
            }
            return Some(TouchOutcome {
                haptic: moved,
                haptic_hold: false,
                needs_render: moved,
                commands: Vec::new(),
                next_tick_ms: None,
            });
        }
        let finished_toolbar_drag = self
            .toolbar_drag
            .take()
            .filter(|d| d.pointer_id == event.id);
        let was_dragged = finished_toolbar_drag.is_some_and(|d| d.dragged);
        if let Some(drag) = finished_toolbar_drag
            && drag.dragged
        {
            self.start_fling_if_fast(
                FlingTarget::Toolbar,
                drag.velocity_px_s,
                drag.last_ms,
                event.time_ms,
            );
        }
        let mut commands = Vec::new();
        let mut needs_render = false;
        if is_idle && !was_dragged {
            let (buttons, _) = toolbar_buttons_for(
                &self.layout,
                &self.toolbar_tools,
                self.session.traditional(),
                self.toolbar_scroll_px,
            );
            let (mid_left, mid_right) = toolbar_middle_range(&self.layout);
            if let Some(btn) = buttons.into_iter().find(|b| {
                let is_edge = matches!(
                    b.action,
                    ToolbarAction::Functions | ToolbarAction::HideKeyboard
                );
                if !is_edge && (self.tools_replaced || event.x < mid_left || event.x > mid_right) {
                    return false;
                }
                b.contains(event.x, event.y)
            }) {
                self.apply_toolbar_action(btn.action, &mut commands, &mut needs_render);
            }
        } else if !is_idle {
            let (ex, ey, ew, eh) = expand_button_rect(&self.layout);
            if event.x >= ex && event.x <= ex + ew && event.y >= ey && event.y <= ey + eh {
                if self.session.is_composing() {
                    self.set_panel(ActivePanel::candidate_grid());
                } else {
                    self.session.dismiss_offers();
                }
                needs_render = true;
            }
        }
        Some(TouchOutcome {
            haptic: false,
            haptic_hold: false,
            needs_render,
            commands,
            next_tick_ms: None,
        })
    }

    pub(in crate::keyboard) fn apply_toolbar_action(
        &mut self,
        action: ToolbarAction,
        commands: &mut Vec<ShellCommand>,
        needs_render: &mut bool,
    ) {
        match action {
            ToolbarAction::Functions => {
                self.open_functions_panel(None);
                *needs_render = true;
            }
            ToolbarAction::LayoutPicker => {
                self.set_panel(ActivePanel::LayoutPicker);
                *needs_render = true;
            }
            ToolbarAction::Symbols => {
                self.open_catalog_panel(CatalogKind::Symbols);
                *needs_render = true;
            }
            ToolbarAction::Emoji => {
                self.open_catalog_panel(CatalogKind::Emoji);
                *needs_render = true;
            }
            ToolbarAction::Edit => {
                self.set_panel(ActivePanel::edit());
                *needs_render = true;
            }
            ToolbarAction::ToggleTraditional => {
                let next = !self.session.traditional();
                self.set_traditional(next);
                commands.push(ShellCommand::SetSetting {
                    key: "traditional".to_owned(),
                    value: next.to_string(),
                });
                *needs_render = true;
            }
            ToolbarAction::ToggleSplitKeyboard => {
                if let Some(cmd) = self.toggle_split_keyboard() {
                    commands.push(cmd);
                    *needs_render = true;
                }
            }
            ToolbarAction::Voice => commands.push(ShellCommand::OpenVoice),
            ToolbarAction::Clipboard => {
                self.open_clipboard_panel(false);
                *needs_render = true;
            }
            ToolbarAction::Translate => {
                if matches!(self.top_bar, crate::top_bar::TopBar::Translate(_)) {
                    commands.extend(self.close_top_bar(true));
                    *needs_render = true;
                } else {
                    commands.push(ShellCommand::OpenTranslate);
                }
            }
            ToolbarAction::Resize => {
                self.start_resize();
                *needs_render = true;
            }
            ToolbarAction::Phrases => {
                self.open_clipboard_panel(true);
                *needs_render = true;
            }
            ToolbarAction::SwitchInputMethod => commands.push(ShellCommand::AdvanceInputMode),
            ToolbarAction::Settings => commands.push(ShellCommand::OpenSettings),
            ToolbarAction::HideKeyboard => commands.push(ShellCommand::HideKeyboard),
        }
    }

    /// 是否处于键盘高度调节模式（供薄壳用 `rawY` 接管手柄上下拖动）。
    pub fn is_resizing(&self) -> bool {
        self.resizing
    }

    /// 进入键盘高度调节模式（关闭当前覆盖面板，把候选条变为拖动手柄）。
    pub fn start_resize(&mut self) {
        self.close_panel();
        self.resizing = true;
        self.resize_start_percent = None;
    }

    /// 退出键盘高度调节模式。
    pub fn stop_resize(&mut self) {
        self.resizing = false;
        self.resize_start_percent = None;
    }

    /// 处理高度手柄上下拖拽（`delta_px` 为手指相对按下点向上移动的像素数；`done` 为抬手结束）。
    pub fn on_resize_drag(&mut self, delta_px: f32, done: bool) -> Vec<ShellCommand> {
        if !self.resizing {
            return Vec::new();
        }
        let base = *self
            .resize_start_percent
            .get_or_insert(self.metrics.height_percent);
        let base_px = (BASE_KEYBOARD_HEIGHT_PT * self.layout.scale).max(1.0);
        let next = (base as f32 + delta_px / base_px * 100.0)
            .round()
            .clamp(70.0, 150.0) as u16;
        if done {
            self.resize_start_percent = None;
        }
        self.metrics.height_percent = next;
        vec![ShellCommand::SetHeightPercent {
            percent: next,
            commit: done,
        }]
    }
}
