//! 顶部自绘浮条（常用语 / 剪贴板编辑条、快捷翻译条）的生命周期、触摸分发、命令拦截与防抖调度。

use bamboo_slip::{TouchEvent, TouchPhase};
use qingjian_learning::{DEFAULT_GROUP, PhraseBook};

use crate::gesture::TouchOutcome;
use crate::keyboard::{MobileKeyboard, min_tick};
use crate::session::{CursorDirection, EditAction, ShellCommand};
use crate::top_bar::phrase_editor::{EditorTarget, PhraseEditorState};
use crate::top_bar::translate::TranslateBarState;
use crate::top_bar::{TopBar, TopBarAction, TopBarDrawMetrics};

impl MobileKeyboard {
    /// 当前顶部浮条占用的逻辑高度（点；未打开时为 0）。
    pub fn extra_top_height_pt(&self) -> f32 {
        self.top_bar.height_pt()
    }

    /// 当前是否打开了顶部自绘浮条（常用语编辑条或快捷翻译条）。
    pub fn has_top_bar(&self) -> bool {
        self.top_bar.is_open()
    }

    /// 当前顶部浮条只读引用（供测试检查状态）。
    pub fn top_bar(&self) -> &TopBar {
        &self.top_bar
    }

    /// 打开常用语新增 / 编辑浮条（关闭当前覆盖面板、停用统计与云联想、返回高度变化命令）。
    pub fn open_phrase_editor(
        &mut self,
        index: Option<usize>,
        fallback_group: &str,
    ) -> Vec<ShellCommand> {
        let mut commands = self.close_top_bar_inner(false);
        self.close_panel();
        self.choice_popup = None;
        self.gesture.cancel_all();
        self.session.reset();
        self.candidates_dirty = true;

        let (initial_text, initial_group, initial_code, groups) =
            self.load_phrase_editor_seed(index, fallback_group);
        let state = PhraseEditorState::for_phrase(
            index,
            &initial_text,
            &initial_group,
            &initial_code,
            groups,
        );
        self.mount_top_bar(TopBar::PhraseEditor(state), &mut commands);
        commands
    }

    /// 打开剪贴板条目编辑浮条。
    pub fn open_clip_editor(&mut self, index: usize, initial_text: &str) -> Vec<ShellCommand> {
        let mut commands = self.close_top_bar_inner(false);
        self.close_panel();
        self.choice_popup = None;
        self.gesture.cancel_all();
        self.session.reset();
        self.candidates_dirty = true;

        let state = PhraseEditorState::for_clip(index, initial_text);
        self.mount_top_bar(TopBar::PhraseEditor(state), &mut commands);
        commands
    }

    /// 打开快捷翻译条（传入当前持久化的源/目标语种代码）。
    pub fn open_translate_bar(&mut self, source: &str, target: &str) -> Vec<ShellCommand> {
        let mut commands = self.close_top_bar_inner(false);
        self.close_panel();
        self.choice_popup = None;
        self.gesture.cancel_all();
        self.session.reset();
        self.candidates_dirty = true;

        let state = TranslateBarState::new(source, target);
        self.mount_top_bar(TopBar::Translate(state), &mut commands);
        commands
    }

    /// 关闭当前顶部浮条；`confirm_translate` 为 `true` 时若翻译条有译文会顺带提交。
    pub fn close_top_bar(&mut self, confirm_translate: bool) -> Vec<ShellCommand> {
        self.close_top_bar_inner(confirm_translate)
    }

    /// 宿主收到云端翻译成功结果后回写到快捷翻译条；返回是否需要重绘与同步 `preedit()`。
    pub fn set_translate_result(&mut self, seq: u64, translated: &str) -> bool {
        let TopBar::Translate(bar) = &mut self.top_bar else {
            return false;
        };
        bar.apply_result(seq, translated)
    }

    /// 宿主收到云端翻译失败后回写到快捷翻译条；返回是否需要重绘。
    pub fn set_translate_error(&mut self, seq: u64, message: &str) -> bool {
        let TopBar::Translate(bar) = &mut self.top_bar else {
            return false;
        };
        bar.apply_error(seq, message)
    }

    fn load_phrase_editor_seed(
        &self,
        index: Option<usize>,
        fallback_group: &str,
    ) -> (String, String, String, Vec<String>) {
        if let Some(dir) = self.session.user_dir() {
            let book = PhraseBook::open(dir);
            let mut groups = book.groups();
            if !groups.iter().any(|g| g == DEFAULT_GROUP) {
                groups.insert(0, DEFAULT_GROUP.to_owned());
            }
            if let Some(item) = index.and_then(|i| book.phrases().get(i)) {
                return (
                    item.text.clone(),
                    item.group.clone(),
                    item.code.clone(),
                    groups,
                );
            }
            let group = if fallback_group.trim().is_empty() {
                DEFAULT_GROUP.to_owned()
            } else {
                fallback_group.trim().to_owned()
            };
            return (String::new(), group, String::new(), groups);
        }
        let mut groups = self.clipboard_cache.groups.clone();
        if !groups.iter().any(|g| g == DEFAULT_GROUP) {
            groups.insert(0, DEFAULT_GROUP.to_owned());
        }
        let group = if fallback_group.trim().is_empty() {
            DEFAULT_GROUP.to_owned()
        } else {
            fallback_group.trim().to_owned()
        };
        (String::new(), group, String::new(), groups)
    }

    fn mount_top_bar(&mut self, next: TopBar, commands: &mut Vec<ShellCommand>) {
        let next_height = next.height_pt();
        let next_return = next
            .return_label_override()
            .map(str::to_owned)
            .unwrap_or_else(|| self.base_return_label.clone());
        self.top_bar = next;
        self.session.set_metered(false);
        self.layout_spec.top_bar_height_pt = next_height;
        self.layout_spec.return_label = next_return;
        self.rebuild_layout();
        commands.push(ShellCommand::TopBarHeightChanged(next_height.round() as u32));
    }

    pub(in crate::keyboard) fn close_top_bar_inner(
        &mut self,
        confirm_translate: bool,
    ) -> Vec<ShellCommand> {
        if !self.top_bar.is_open() {
            return Vec::new();
        }
        let mut commands = Vec::new();
        let prev = std::mem::take(&mut self.top_bar);
        if let TopBar::Translate(bar) = prev {
            commands.push(ShellCommand::TranslateCancel);
            if confirm_translate && !bar.live_translation.is_empty() {
                commands.push(ShellCommand::CommitText(bar.live_translation));
            }
        }
        self.set_code_input_mode(false);
        self.session.set_metered(true);
        self.session.reset();
        self.gesture.reset_candidate_scroll();
        self.candidates_dirty = true;
        self.layout_spec.top_bar_height_pt = 0.0;
        self.layout_spec.return_label = self.base_return_label.clone();
        self.rebuild_layout();
        commands.push(ShellCommand::TopBarHeightChanged(0));
        commands
    }

    /// 渲染后把顶栏计算出的滚动偏移 / 翻译条窗口起止写回状态。
    pub(in crate::keyboard) fn sync_top_bar_metrics(&mut self, metrics: TopBarDrawMetrics) {
        match (metrics, &mut self.top_bar) {
            (TopBarDrawMetrics::PhraseScroll(scroll), TopBar::PhraseEditor(s)) => {
                s.text_scroll_px = scroll;
            }
            (
                TopBarDrawMetrics::TranslateWindow {
                    drawn_start,
                    drawn_left,
                },
                TopBar::Translate(s),
            ) => {
                s.drawn_start = drawn_start;
                s.drawn_left = drawn_left;
            }
            _ => {}
        }
    }

    /// 尝试由顶部浮条消费触摸事件（命中顶栏区或已被顶栏捕获的指针）。
    pub(in crate::keyboard) fn handle_top_bar_touch(
        &mut self,
        event: TouchEvent,
    ) -> Option<TouchOutcome> {
        if !self.top_bar.is_open() {
            return None;
        }
        let captured = self.top_bar.captures_pointer(event.id);
        let in_bar = event.phase == TouchPhase::Down && self.layout.in_top_bar(event.y);
        if !captured && !in_bar {
            return None;
        }
        let (haptic, mut needs_render, actions) = self.top_bar.handle_touch(
            event,
            &self.layout,
            self.surface.painter_mut(),
            &self.palette,
        );
        let mut commands = Vec::new();
        for action in actions {
            let changed = self.apply_top_bar_action(action, event.time_ms, &mut commands);
            needs_render |= changed;
        }
        if self.candidates_dirty {
            self.ensure_candidate_slots();
        }
        Some(TouchOutcome {
            haptic,
            haptic_hold: false,
            needs_render,
            commands,
            next_tick_ms: self.top_bar_next_tick_ms(event.time_ms),
        })
    }

    fn apply_top_bar_action(
        &mut self,
        action: TopBarAction,
        now_ms: u64,
        commands: &mut Vec<ShellCommand>,
    ) -> bool {
        match action {
            TopBarAction::CursorMoved => {
                // 挪动光标或切换格位时，先把在组句的拼音收尾清掉（跟外部输入框行为一致）
                if self.session.is_composing() {
                    self.session.reset();
                    self.gesture.reset_candidate_scroll();
                    self.candidates_dirty = true;
                    return true;
                }
                false
            }
            TopBarAction::SetCodeInputMode(enabled) => {
                self.session.reset();
                self.set_code_input_mode(enabled);
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            TopBarAction::CancelPhrase { is_phrase } => {
                commands.extend(self.close_top_bar_inner(false));
                self.open_clipboard_panel(is_phrase);
                true
            }
            TopBarAction::SavePhrase { .. } => {
                self.settle_composing_into_top_bar();
                let saved_info = match &self.top_bar {
                    TopBar::PhraseEditor(s) => match s.target {
                        EditorTarget::Phrase { index } => Some((
                            index,
                            s.text.as_str().to_owned(),
                            s.chosen_group(),
                            s.code.as_str().to_owned(),
                        )),
                        EditorTarget::Clip { .. } => None,
                    },
                    _ => None,
                };
                if let Some((index, text, group, code)) = saved_info
                    && !text.trim().is_empty()
                {
                    let _ = self.save_phrase_entry(index, &text, &group, &code);
                    let trimmed_group = group.trim();
                    self.last_phrase_group = if trimmed_group.is_empty() {
                        DEFAULT_GROUP.to_owned()
                    } else {
                        trimmed_group.to_owned()
                    };
                }
                commands.extend(self.close_top_bar_inner(false));
                self.open_clipboard_panel(true);
                true
            }
            TopBarAction::SaveClip { .. } => {
                self.settle_composing_into_top_bar();
                let saved_info = match &self.top_bar {
                    TopBar::PhraseEditor(s) => match s.target {
                        EditorTarget::Clip { index } => Some((index, s.text.as_str().to_owned())),
                        EditorTarget::Phrase { .. } => None,
                    },
                    _ => None,
                };
                if let Some((index, text)) = saved_info {
                    let _ = self.update_clip_entry(index, &text);
                    commands.push(ShellCommand::ClipboardChanged);
                }
                commands.extend(self.close_top_bar_inner(false));
                self.open_clipboard_panel(false);
                true
            }
            TopBarAction::TranslateLanguagesChanged { source, target } => {
                commands.push(ShellCommand::SetSetting {
                    key: "translate_source".to_owned(),
                    value: source.to_owned(),
                });
                commands.push(ShellCommand::SetSetting {
                    key: "translate_target".to_owned(),
                    value: target.to_owned(),
                });
                if let TopBar::Translate(bar) = &mut self.top_bar {
                    bar.schedule_immediate(now_ms);
                    if let Some((seq, text, src, tgt)) = bar.take_due_request(now_ms) {
                        commands.push(ShellCommand::TranslateRequest {
                            seq,
                            text,
                            source: src.to_owned(),
                            target: tgt.to_owned(),
                        });
                    }
                }
                true
            }
            TopBarAction::TranslateCleared => {
                self.session.reset();
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                if let TopBar::Translate(bar) = &mut self.top_bar {
                    let _ = bar.on_source_edited(now_ms);
                }
                commands.push(ShellCommand::TranslateCancel);
                true
            }
            TopBarAction::TranslateCancel => {
                commands.extend(self.close_top_bar_inner(false));
                true
            }
            TopBarAction::TranslateConfirm => {
                commands.extend(self.close_top_bar_inner(true));
                true
            }
        }
    }

    fn settle_composing_into_top_bar(&mut self) {
        if let Some(ShellCommand::CommitText(settled)) = self.session.settle() {
            match &mut self.top_bar {
                TopBar::PhraseEditor(s) => {
                    let _ = s.insert_text(&settled);
                }
                TopBar::Translate(s) => {
                    let _ = s.insert_text(&settled);
                }
                TopBar::None => {}
            }
        }
    }

    /// 定时驱动快捷翻译防抖到期发射 `TranslateRequest`。
    pub(in crate::keyboard) fn tick_top_bar(&mut self, now_ms: u64) -> Option<TouchOutcome> {
        let TopBar::Translate(bar) = &mut self.top_bar else {
            return None;
        };
        let (seq, text, src, tgt) = bar.take_due_request(now_ms)?;
        Some(TouchOutcome {
            haptic: false,
            haptic_hold: false,
            needs_render: true,
            commands: vec![ShellCommand::TranslateRequest {
                seq,
                text,
                source: src.to_owned(),
                target: tgt.to_owned(),
            }],
            next_tick_ms: min_tick(self.gesture.next_tick_ms(now_ms), self.fling_next_tick_ms()),
        })
    }

    pub(in crate::keyboard) fn top_bar_next_tick_ms(&self, now_ms: u64) -> Option<u64> {
        match &self.top_bar {
            TopBar::Translate(bar) => bar.next_tick_ms(now_ms),
            _ => None,
        }
    }

    /// 顶部浮条打开期间，把键盘/候选/面板产出的文本编辑命令全部截留在浮条内部，不碰外部输入框。
    pub(in crate::keyboard) fn intercept_top_bar_commands(
        &mut self,
        commands: &mut Vec<ShellCommand>,
        now_ms: u64,
    ) -> bool {
        if !self.top_bar.is_open() || commands.is_empty() {
            return false;
        }
        let incoming = std::mem::take(commands);
        let mut out = Vec::with_capacity(incoming.len());
        let mut bar_changed = false;
        let mut translate_source_touched = false;

        for cmd in incoming {
            if !self.top_bar.is_open() {
                out.push(cmd);
                continue;
            }
            match cmd {
                ShellCommand::CommitText(text) => {
                    let changed = match &mut self.top_bar {
                        TopBar::PhraseEditor(s) => s.insert_text(&text),
                        TopBar::Translate(s) => {
                            translate_source_touched = true;
                            s.insert_text(&text)
                        }
                        TopBar::None => false,
                    };
                    bar_changed |= changed;
                }
                ShellCommand::CommitPair { text, back } => {
                    let changed = match &mut self.top_bar {
                        TopBar::PhraseEditor(s) => s.insert_pair(&text, back as usize),
                        TopBar::Translate(s) => {
                            translate_source_touched = true;
                            s.insert_pair(&text, back as usize)
                        }
                        TopBar::None => false,
                    };
                    bar_changed |= changed;
                }
                ShellCommand::SkipCloser(closer) => {
                    let changed = match &mut self.top_bar {
                        TopBar::PhraseEditor(s) => s.skip_closer(&closer),
                        TopBar::Translate(s) => {
                            translate_source_touched = true;
                            s.skip_closer(&closer)
                        }
                        TopBar::None => false,
                    };
                    bar_changed |= changed;
                }
                ShellCommand::DeletePair { open, close } => {
                    let changed = match &mut self.top_bar {
                        TopBar::PhraseEditor(s) => s.delete_pair(&open, &close),
                        TopBar::Translate(s) => {
                            translate_source_touched = true;
                            s.delete_pair(&open, &close)
                        }
                        TopBar::None => false,
                    };
                    bar_changed |= changed;
                }
                ShellCommand::DeleteBackward(count) => {
                    let changed = match &mut self.top_bar {
                        TopBar::PhraseEditor(s) => s.delete_backward(count as usize),
                        TopBar::Translate(s) => {
                            translate_source_touched = true;
                            s.delete_backward(count as usize)
                        }
                        TopBar::None => false,
                    };
                    bar_changed |= changed;
                }
                ShellCommand::MoveCursor(delta) => {
                    let changed = match &mut self.top_bar {
                        TopBar::PhraseEditor(s) => s.move_cursor(delta),
                        TopBar::Translate(s) => s.move_cursor(delta),
                        TopBar::None => false,
                    };
                    bar_changed |= changed;
                }
                ShellCommand::InsertNewline => match &mut self.top_bar {
                    TopBar::PhraseEditor(s) => {
                        bar_changed |= s.insert_newline();
                    }
                    TopBar::Translate(_) => {
                        out.extend(self.close_top_bar_inner(true));
                        bar_changed = true;
                    }
                    TopBar::None => {}
                },
                ShellCommand::ClearBeforeCursor => {
                    let removed = match &mut self.top_bar {
                        TopBar::PhraseEditor(s) => s.clear_before_cursor(),
                        TopBar::Translate(s) => {
                            translate_source_touched = true;
                            s.clear_before_cursor()
                        }
                        TopBar::None => String::new(),
                    };
                    if !removed.is_empty() {
                        self.offer_undo_clear(&removed);
                        bar_changed = true;
                    }
                }
                ShellCommand::PrepareBackspace => {
                    let snap = self.top_bar_text_before_cursor();
                    self.set_before_backspace(&snap);
                }
                ShellCommand::DeleteLine => {
                    let remaining = self.top_bar_text_before_cursor();
                    let to_delete = self.apply_delete_line(&remaining);
                    if !to_delete.is_empty() {
                        let n = to_delete.chars().count();
                        bar_changed |= self.top_bar_delete_backward(n);
                        translate_source_touched = matches!(self.top_bar, TopBar::Translate(_));
                    }
                }
                ShellCommand::DeleteWord => {
                    let remaining = self.top_bar_text_before_cursor();
                    let to_delete = self.apply_delete_word(&remaining);
                    if !to_delete.is_empty() {
                        let n = to_delete.chars().count();
                        bar_changed |= self.top_bar_delete_backward(n);
                        translate_source_touched = matches!(self.top_bar, TopBar::Translate(_));
                    }
                }
                ShellCommand::DeleteDragStep(steps) => {
                    for _ in 0..steps.max(1) {
                        let remaining = self.top_bar_text_before_cursor();
                        let Some(to_delete) = self.apply_delete_drag_step(&remaining) else {
                            break;
                        };
                        if !to_delete.is_empty() {
                            let n = to_delete.chars().count();
                            bar_changed |= self.top_bar_delete_backward(n);
                            translate_source_touched = matches!(self.top_bar, TopBar::Translate(_));
                        }
                    }
                }
                ShellCommand::EndDeleteDrag => {
                    let now = self.top_bar_text_before_cursor();
                    let _ = self.finish_delete_drag(&now);
                }
                ShellCommand::Edit(action) => {
                    let moved = self.apply_edit_to_top_bar(action, &mut out);
                    bar_changed |= moved;
                    if matches!(self.top_bar, TopBar::Translate(_))
                        && matches!(action, EditAction::Cut)
                    {
                        translate_source_touched = true;
                    }
                }
                other => out.push(other),
            }
        }

        if translate_source_touched
            && let TopBar::Translate(bar) = &mut self.top_bar
            && bar.on_source_edited(now_ms)
        {
            out.push(ShellCommand::TranslateCancel);
        }

        *commands = out;
        bar_changed
    }

    fn top_bar_text_before_cursor(&self) -> String {
        match &self.top_bar {
            TopBar::PhraseEditor(s) => s.text_before_cursor(),
            TopBar::Translate(s) => s.text_before_cursor(),
            TopBar::None => String::new(),
        }
    }

    fn top_bar_delete_backward(&mut self, count: usize) -> bool {
        match &mut self.top_bar {
            TopBar::PhraseEditor(s) => s.delete_backward(count),
            TopBar::Translate(s) => s.delete_backward(count),
            TopBar::None => false,
        }
    }

    fn apply_edit_to_top_bar(&mut self, action: EditAction, out: &mut Vec<ShellCommand>) -> bool {
        let buf = match &mut self.top_bar {
            TopBar::PhraseEditor(s) => s.active_buffer_mut(),
            TopBar::Translate(s) => &mut s.text,
            TopBar::None => return false,
        };
        match action {
            EditAction::Move { direction, .. } => match direction {
                CursorDirection::Up => buf.move_line_up(),
                CursorDirection::Down => buf.move_line_down(),
                CursorDirection::Left => buf.move_cursor(-1),
                CursorDirection::Right => buf.move_cursor(1),
                CursorDirection::Start => buf.move_line_start(),
                CursorDirection::End => buf.move_line_end(),
            },
            EditAction::Copy => {
                if !buf.is_empty() {
                    out.push(ShellCommand::CopyToClipboard(buf.as_str().to_owned()));
                }
                false
            }
            EditAction::Cut => {
                if !buf.is_empty() {
                    out.push(ShellCommand::CopyToClipboard(buf.as_str().to_owned()));
                    buf.clear();
                    true
                } else {
                    false
                }
            }
            EditAction::SelectAll | EditAction::Paste => false,
        }
    }
}
