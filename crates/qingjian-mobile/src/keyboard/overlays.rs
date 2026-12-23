//! 共享自绘浮层状态控制：全屏图片预览、顶部轻提示条、验证码胶囊与同步霓虹灯。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::gesture::TouchOutcome;
use crate::keyboard::MobileKeyboard;
use crate::overlays::{
    ImagePreviewState, NoticeState, OtpChipState, OtpPart, PreviewButton, hit_test_image_preview,
    hit_test_notice, hit_test_otp_chip,
};
use crate::session::ShellCommand;

impl MobileKeyboard {
    /// 打开全屏剪贴板图片预览浮层；若路径为空返回 false。
    pub fn open_image_preview(&mut self, path: &str) -> bool {
        if path.is_empty() {
            return false;
        }
        self.choice_popup = None;
        self.fling = None;
        self.panel_drag = None;
        self.overlays.image_preview = Some(ImagePreviewState::new(path.to_owned()));
        true
    }

    /// 关闭全屏图片预览并立即释放预览位图缓存；若此前开着返回 true。
    pub fn close_image_preview(&mut self) -> bool {
        let was_open = self.overlays.image_preview.take().is_some();
        if was_open {
            self.surface.clear_preview_image();
        }
        was_open
    }

    /// 当前是否正展示全屏图片预览。
    pub fn has_image_preview(&self) -> bool {
        self.overlays.image_preview.is_some()
    }

    /// 在候选条/工具栏位置显示一条轻提示（`action_id` 非空表示点它后通过 `ShellCommand::NoticeAction` 回调宿主）。
    /// 返回需要预约的下次 tick 毫秒数。
    pub fn show_notice(
        &mut self,
        message: &str,
        action_id: &str,
        duration_ms: u64,
        now_ms: u64,
    ) -> Option<u64> {
        if message.is_empty() {
            self.hide_notice();
            return None;
        }
        let duration = if duration_ms == 0 { 3000 } else { duration_ms };
        self.overlays.notice = Some(NoticeState {
            message: message.to_owned(),
            action_id: action_id.to_owned(),
            expires_at_ms: now_ms.saturating_add(duration),
            pressed: None,
            keeps_expand: !self.panel.is_open() && !self.session.candidates().is_empty(),
        });
        self.pending_tick_ms(now_ms)
    }

    /// 收起顶部提示条；若此前显示中返回 true。
    pub fn hide_notice(&mut self) -> bool {
        self.overlays.notice.take().is_some()
    }

    /// 当前是否正显示顶部提示条。
    pub fn has_notice(&self) -> bool {
        self.overlays.notice.is_some()
    }

    /// 当前顶部提示条文案（未显示时返回空串）。
    pub fn notice_text(&self) -> &str {
        self.overlays
            .notice
            .as_ref()
            .map_or("", |n| n.message.as_str())
    }

    /// 显示剪贴板验证码一键填入胶囊；返回需要预约的下次 tick 毫秒数。
    pub fn show_otp_suggestion(
        &mut self,
        code: &str,
        expires_in_ms: u64,
        now_ms: u64,
    ) -> Option<u64> {
        if code.is_empty() || expires_in_ms == 0 {
            self.hide_otp_suggestion();
            return None;
        }
        self.overlays.otp = Some(OtpChipState {
            code: code.to_owned(),
            expires_at_ms: now_ms.saturating_add(expires_in_ms),
            pressed: None,
        });
        self.pending_tick_ms(now_ms)
    }

    /// 收起验证码胶囊；若此前显示中返回 true。
    pub fn hide_otp_suggestion(&mut self) -> bool {
        self.overlays.otp.take().is_some()
    }

    /// 当前是否正显示验证码胶囊。
    pub fn has_otp_suggestion(&self) -> bool {
        self.overlays.otp.is_some()
    }

    /// 触发局域网剪贴板同步边缘霓虹灯（`phase`: `"started"` / `"progress"` / `"finished"` / `"failed"` / `"stop"`）。
    /// 返回是否需要立刻重绘以及下次动画 tick 延迟。
    pub fn trigger_sync_neon(
        &mut self,
        phase: &str,
        speed_bytes_per_sec: u64,
        animated: bool,
        now_ms: u64,
    ) -> (bool, Option<u64>) {
        match phase {
            "started" => {
                self.overlays.neon.start(now_ms, animated);
                (true, self.pending_tick_ms(now_ms))
            }
            "progress" => {
                self.overlays.neon.update_speed(speed_bytes_per_sec, now_ms);
                (self.overlays.neon.is_active(), self.pending_tick_ms(now_ms))
            }
            "finished" => {
                self.overlays.neon.finish(true, now_ms, animated);
                (true, self.pending_tick_ms(now_ms))
            }
            "failed" => {
                self.overlays.neon.finish(false, now_ms, animated);
                (true, self.pending_tick_ms(now_ms))
            }
            "stop" => {
                let changed = self.overlays.neon.stop();
                (changed, None)
            }
            _ => (false, self.pending_tick_ms(now_ms)),
        }
    }

    /// 同步霓虹灯当前是否处于活跃动画状态。
    pub fn is_sync_neon_active(&self) -> bool {
        self.overlays.neon.is_active()
    }

    /// 导出图片缓存统计 `(缩略图张数, 缩略图字节数, 是否持有预览图)`（供单测与内存检查）。
    pub fn overlay_image_cache_stats(&self) -> (usize, usize, bool) {
        self.surface.image_cache_stats()
    }

    /// 按下提示条或胶囊以外的地方时收起它们，按下照常交给键盘；收起了返回 true。
    pub(in crate::keyboard) fn dismiss_strip_overlay_on_down(&mut self, event: TouchEvent) -> bool {
        if event.phase != TouchPhase::Down {
            return false;
        }
        if let Some(notice) = &self.overlays.notice {
            return !hit_test_notice(&self.layout, notice, event.x, event.y) && self.hide_notice();
        }
        if self.otp_visible() && self.hit_otp(event).is_none() {
            return self.hide_otp_suggestion();
        }
        false
    }

    /// 触摸事件拦截：优先级为 顶部提示条 > 全屏图片预览 > 验证码胶囊。提示条与胶囊只认按在它上面的那根手指，
    /// 其他手指的抬起要照常交给键盘，否则那个键会一直按着。
    pub(in crate::keyboard) fn handle_overlay_touch(
        &mut self,
        event: TouchEvent,
    ) -> Option<TouchOutcome> {
        self.handle_notice_touch(event)
            .or_else(|| self.handle_preview_touch(event))
            .or_else(|| self.handle_otp_touch(event))
    }

    fn handle_notice_touch(&mut self, event: TouchEvent) -> Option<TouchOutcome> {
        let notice = self.overlays.notice.as_mut()?;
        let hit = hit_test_notice(&self.layout, notice, event.x, event.y);
        if event.phase == TouchPhase::Down {
            if !hit || notice.pressed.is_some() {
                return None;
            }
            notice.pressed = Some(event.id);
            return Some(self.overlay_press());
        }
        if notice.pressed != Some(event.id) {
            return None;
        }
        let mut commands = Vec::new();
        match event.phase {
            TouchPhase::Up if hit => {
                let action_id = std::mem::take(&mut notice.action_id);
                self.overlays.notice = None;
                if !action_id.is_empty() {
                    commands.push(ShellCommand::NoticeAction(action_id));
                }
            }
            TouchPhase::Move if hit => return Some(overlay_outcome(false, commands)),
            _ => notice.pressed = None,
        }
        Some(overlay_outcome(true, commands))
    }

    /// 预览打开时吞掉整个键盘区域的触摸。
    fn handle_preview_touch(&mut self, event: TouchEvent) -> Option<TouchOutcome> {
        self.overlays.image_preview.as_ref()?;
        let ended = matches!(event.phase, TouchPhase::Up | TouchPhase::Cancel);
        // 长按打开预览的那根手指抬起时不能把刚打开的预览关掉
        if self.clip_preview_pointer == Some(event.id) {
            if ended {
                self.clip_preview_pointer = None;
            }
            return Some(overlay_outcome(false, Vec::new()));
        }
        let hit = hit_test_image_preview(&self.layout, event.x, event.y);
        let preview = self.overlays.image_preview.as_mut()?;
        if event.phase == TouchPhase::Down {
            if preview.pointer.is_some() {
                return Some(overlay_outcome(false, Vec::new()));
            }
            preview.pointer = Some(event.id);
            preview.pressed = hit;
            return Some(if hit.is_some() {
                self.overlay_press()
            } else {
                overlay_outcome(false, Vec::new())
            });
        }
        if preview.pointer != Some(event.id) {
            return Some(overlay_outcome(false, Vec::new()));
        }
        if event.phase == TouchPhase::Move {
            let changed = preview.pressed != hit;
            preview.pressed = hit;
            return Some(overlay_outcome(changed, Vec::new()));
        }
        preview.pointer = None;
        let pressed = preview.pressed.take();
        let mut commands = Vec::new();
        if event.phase == TouchPhase::Up && pressed == hit {
            let path = preview.path.clone();
            match hit {
                Some(PreviewButton::Save) => commands.push(ShellCommand::SaveImage(path)),
                Some(PreviewButton::Primary) => {
                    self.close_image_preview();
                    self.close_panel();
                    commands.push(ShellCommand::CommitImage(path));
                }
                Some(PreviewButton::Back) | None => {
                    self.close_image_preview();
                }
            }
        }
        Some(overlay_outcome(true, commands))
    }

    fn handle_otp_touch(&mut self, event: TouchEvent) -> Option<TouchOutcome> {
        if !self.otp_visible() {
            return None;
        }
        let hit = self.hit_otp(event);
        let otp = self.overlays.otp.as_mut()?;
        if event.phase == TouchPhase::Down {
            if hit.is_none() || otp.pressed.is_some() {
                return None;
            }
            otp.pressed = hit.map(|part| (event.id, part));
            return Some(self.overlay_press());
        }
        let (_, part) = otp.pressed.filter(|(id, _)| *id == event.id)?;
        let mut commands = Vec::new();
        match event.phase {
            TouchPhase::Up if hit == Some(part) => {
                let code = std::mem::take(&mut otp.code);
                self.overlays.otp = None;
                if part == OtpPart::Fill {
                    commands.push(ShellCommand::CommitText(code.clone()));
                    commands.push(ShellCommand::OtpConsumed(code));
                }
            }
            TouchPhase::Up | TouchPhase::Cancel => otp.pressed = None,
            _ => return Some(overlay_outcome(false, commands)),
        }
        Some(overlay_outcome(true, commands))
    }

    /// 胶囊画在候选条上，面板或提示条盖住时不收触摸。
    fn otp_visible(&self) -> bool {
        self.overlays.otp.is_some() && self.overlays.notice.is_none() && !self.panel.is_open()
    }

    fn hit_otp(&mut self, event: TouchEvent) -> Option<OtpPart> {
        let otp = self.overlays.otp.as_ref()?;
        hit_test_otp_chip(
            &self.layout,
            self.surface.painter_mut(),
            &self.palette,
            &otp.code,
            event.x,
            event.y,
        )
    }

    fn overlay_press(&self) -> TouchOutcome {
        TouchOutcome {
            haptic: self.quick_toggles.haptic,
            ..overlay_outcome(true, Vec::new())
        }
    }

    /// 定时推进提示条/验证码过期与同步霓虹灯动画；返回本帧是否需要重绘。
    pub(in crate::keyboard) fn tick_overlays(&mut self, now_ms: u64) -> bool {
        let mut needs_render = false;
        if let Some(notice) = &self.overlays.notice
            && now_ms >= notice.expires_at_ms
        {
            self.overlays.notice = None;
            needs_render = true;
        }
        if let Some(otp) = &self.overlays.otp
            && now_ms >= otp.expires_at_ms
        {
            self.overlays.otp = None;
            needs_render = true;
        }
        if self.overlays.neon.tick(now_ms) {
            needs_render = true;
        }
        needs_render
    }

    /// 计算共享浮层最近一次需要触发定时器的延迟毫秒数。
    pub(in crate::keyboard) fn overlays_next_tick_ms(&self, now_ms: u64) -> Option<u64> {
        let mut earliest = self.overlays.neon.next_tick_ms();
        if let Some(notice) = &self.overlays.notice {
            let delay = notice.expires_at_ms.saturating_sub(now_ms).max(1);
            earliest = Some(earliest.map_or(delay, |e| e.min(delay)));
        }
        if let Some(otp) = &self.overlays.otp {
            let delay = otp.expires_at_ms.saturating_sub(now_ms).max(1);
            earliest = Some(earliest.map_or(delay, |e| e.min(delay)));
        }
        earliest
    }

    /// 按这次产生的命令更新浮层：上屏或删字时收起提示条与胶囊，`ShowNotice` 显示成提示条。
    pub(in crate::keyboard) fn reconcile_overlay_commands(
        &mut self,
        commands: &[ShellCommand],
        now_ms: u64,
    ) -> bool {
        let mut changed = false;
        let has_typing = commands.iter().any(|cmd| {
            matches!(
                cmd,
                ShellCommand::CommitText(_)
                    | ShellCommand::DeleteBackward(_)
                    | ShellCommand::CommitPair { .. }
                    | ShellCommand::SkipCloser(_)
                    | ShellCommand::DeletePair { .. }
            )
        });
        if has_typing {
            if self.overlays.notice.take().is_some() {
                changed = true;
            }
            if self.overlays.otp.take().is_some() {
                changed = true;
            }
        }
        let notice_text = commands.iter().rev().find_map(|cmd| match cmd {
            ShellCommand::ShowNotice(text) if !text.is_empty() => Some(text.clone()),
            _ => None,
        });
        if let Some(text) = notice_text {
            let _ = self.show_notice(&text, "", 2500, now_ms);
            changed = true;
        }
        changed
    }

    /// 清空全部瞬态浮层（会话重置 / 键盘收起）。
    pub(in crate::keyboard) fn clear_overlays(&mut self) {
        self.overlays.notice = None;
        self.overlays.otp = None;
        let _ = self.close_image_preview();
        let _ = self.overlays.neon.stop();
        self.surface.clear_thumbnails();
    }
}

/// 浮层吃掉的触摸的结果；下次定时由 [`MobileKeyboard::on_touch`] 统一并入。
fn overlay_outcome(needs_render: bool, commands: Vec<ShellCommand>) -> TouchOutcome {
    TouchOutcome {
        haptic: false,
        haptic_hold: false,
        needs_render,
        commands,
        next_tick_ms: None,
    }
}
