//! 单个按键动作与长按 / 上滑角标字符的上屏，以及拼音行点按定位。

use qingjian_core::TouchHint;

use crate::keyboard::MobileKeyboard;
use crate::layout::{KeyAction, KeyboardMode};
use crate::panel::CatalogKind;
use crate::session::ShellCommand;

pub(in crate::keyboard) fn nine_key_digit_letters(digit: char) -> &'static str {
    match digit {
        '2' => "ABC",
        '3' => "DEF",
        '4' => "GHI",
        '5' => "JKL",
        '6' => "MNO",
        '7' => "PQRS",
        '8' => "TUV",
        '9' => "WXYZ",
        _ => "",
    }
}

impl MobileKeyboard {
    pub(in crate::keyboard) fn apply_key_action(
        &mut self,
        action: KeyAction,
        flicked: bool,
        repeat: bool,
        touch_hint: Option<TouchHint>,
        commands: &mut Vec<ShellCommand>,
    ) -> bool {
        if !matches!(action, KeyAction::Backspace) {
            self.before_backspace = None;
        }
        match action {
            KeyAction::Letter { ch, flick } => {
                if flicked && let Some(symbol) = flick {
                    self.apply_key_choice(&symbol, commands);
                } else {
                    let upper = self.gesture.shift().is_upper();
                    if let Some(cmd) = self.session.push_letter_with_hint(ch, upper, touch_hint) {
                        commands.push(cmd);
                    }
                    self.gesture.consume_letter_shift();
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::NineKeyDigit(digit) => {
                if flicked {
                    commands.extend(self.session.commit_symbol(&digit.to_string()));
                } else if let Some(cmd) = self.session.push_nine_key_with_hint(digit, touch_hint) {
                    commands.push(cmd);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::PairKey { code, flick } => {
                if flicked && let Some(symbol) = flick {
                    self.apply_key_choice(&symbol, commands);
                } else if let Some(cmd) = self.session.push_fourteen_key(code) {
                    commands.push(cmd);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::Separator => {
                self.session.push_separator();
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::ZhuyinKey(code) => {
                if let Some(cmd) = self.session.push_zhuyin(code) {
                    commands.push(cmd);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::StrokeKey { code, digit } => {
                if flicked {
                    commands.extend(self.session.commit_symbol(&digit.to_string()));
                } else if code == '\'' {
                    self.session.push_separator();
                } else if matches!(code, ':' | ';') {
                    let text = self.session.punctuate(code);
                    commands.extend(self.session.commit_symbol(&text));
                } else if let Some(cmd) = self.session.push_stroke(code) {
                    commands.push(cmd);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::SemicolonShift => {
                if let Some(cmd) = self.session.push_letter(';', false) {
                    commands.push(cmd);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::Text(text) => {
                commands.extend(self.session.commit_symbol(&text));
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::Punct { full: _, half } => {
                let text = self.session.punctuate(half);
                commands.extend(self.session.commit_symbol(&text));
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::Shift => true,
            KeyAction::Backspace => {
                let cfg = self.gesture.config();
                let needs_snapshot =
                    cfg.flick_clear || cfg.flick_delete_line || cfg.flick_delete_word;
                if !repeat && !self.session.is_composing() && needs_snapshot {
                    commands.push(ShellCommand::PrepareBackspace);
                }
                if let Some(cmd) = self.session.backspace(repeat) {
                    commands.push(cmd);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::Clear => {
                self.session.clear();
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::Space => {
                commands.extend(self.session.space());
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::Return => {
                if let Some(cmd) = self.session.return_key() {
                    commands.push(cmd);
                }
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                true
            }
            KeyAction::ToggleLanguage => {
                if let Some(cmd) = self.session.toggle_language() {
                    commands.push(cmd);
                }
                self.metrics.chinese_mode = self.session.chinese_mode();
                self.sync_language_spec();
                self.gesture.reset_shift();
                self.gesture.reset_candidate_scroll();
                self.rebuild_layout();
                self.push_language_settings(commands);
                true
            }
            KeyAction::SwitchMode(next_mode) => {
                if self.session.is_composing()
                    && !self.session.expression_mode()
                    && !self.session.unicode_entry()
                {
                    commands.extend(self.session.select_first_or_raw());
                }
                commands.extend(self.set_mode(next_mode));
                true
            }
            KeyAction::OpenSymbolsPanel => {
                if self.session.is_composing() {
                    commands.extend(self.session.select_first_or_raw());
                }
                self.open_catalog_panel(CatalogKind::Symbols);
                true
            }
            KeyAction::ReturnToPrimary => {
                if self.session.is_composing()
                    && !self.session.expression_mode()
                    && !self.session.unicode_entry()
                {
                    commands.extend(self.session.select_first_or_raw());
                }
                let target = self.primary_mode;
                commands.extend(self.set_mode(target));
                true
            }
            KeyAction::Globe => {
                commands.push(ShellCommand::AdvanceInputMode);
                false
            }
        }
    }

    /// 长按/上滑角标字符提交：
    /// 全键盘选小写按常规字母输入；九宫格/十四键组句中选小写直接入缓冲区；
    /// 命中 `FULL_WIDTH_HINTS` 的标点先经 `punctuate()` 按全半角规则转换再上屏。
    pub(in crate::keyboard) fn apply_key_choice(
        &mut self,
        text: &str,
        commands: &mut Vec<ShellCommand>,
    ) {
        const FULL_WIDTH_HINTS: &str = "!?:;()~,.";
        let single = {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(c),
                _ => None,
            }
        };
        if let Some(ch) = single.filter(|c| c.is_ascii_lowercase()) {
            if !matches!(self.mode, KeyboardMode::NineKey | KeyboardMode::FourteenKey) {
                let upper = self.gesture.shift().is_upper();
                if let Some(cmd) = self.session.push_letter(ch, upper) {
                    commands.push(cmd);
                }
                self.gesture.consume_letter_shift();
                return;
            }
            if self.session.is_composing() {
                self.session.push_raw_letter(ch);
                return;
            }
        }
        if let Some(ch) = single.filter(|c| c.is_ascii_uppercase())
            && !matches!(self.mode, KeyboardMode::NineKey | KeyboardMode::FourteenKey)
            && !self.session.is_composing()
            && self.session.takes_mode_letter(ch)
        {
            if let Some(cmd) = self.session.push_letter(ch, true) {
                commands.push(cmd);
            }
            self.gesture.consume_letter_shift();
            return;
        }
        let out = match single.filter(|c| FULL_WIDTH_HINTS.contains(*c)) {
            Some(half) => self.session.punctuate(half),
            None => text.to_owned(),
        };
        commands.extend(self.session.commit_symbol(&out));
    }

    /// 根据点击拼音行的水平像素位置，计算最接近的字符下标（用于 `move_caret`）。
    pub(in crate::keyboard) fn preedit_char_index_at(&mut self, px: f32) -> usize {
        let preedit = self.session.preedit().to_owned();
        let scale = self.layout.scale;
        let ts = self.layout_spec.text_scale();
        let style = crate::panel::chrome::text_style(
            13.0 * ts,
            scale,
            bamboo_slip::FontWeight::REGULAR,
            self.palette.gloss,
            self.palette.text_gamma,
        );
        let origin_x = 12.0 * scale;
        let rel_x = (px - origin_x).max(0.0);
        let painter = self.surface.painter_mut();
        let mut best_idx = 0usize;
        let mut best_dist = rel_x;
        let mut prefix = String::new();
        for (i, ch) in preedit.chars().enumerate() {
            prefix.push(ch);
            let w = painter.measure(&prefix, &style).width;
            let dist = (w - rel_x).abs();
            if dist <= best_dist {
                best_dist = dist;
                best_idx = i + 1;
            }
        }
        best_idx
    }
}
