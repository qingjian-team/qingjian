//! 长按选择气泡：键帽与候选的长按弹出、跟手选择与上屏。

use bamboo_slip::{TouchEvent, TouchPhase};

use crate::gesture::{ActiveChoicePopup, ChoiceItem, ChoiceKind, TouchOutcome};
use crate::keyboard::MobileKeyboard;
use crate::keyboard::action::key::nine_key_digit_letters;
use crate::layout::KeyAction;
use crate::panel::{ActivePanel, CatalogKind, record_catalog_use};
use crate::session::{InputLanguage, ShellCommand};
use crate::surface::measure_choice_widths;

impl MobileKeyboard {
    pub(in crate::keyboard) fn handle_choice_popup_touch(
        &mut self,
        event: TouchEvent,
    ) -> Option<TouchOutcome> {
        let pointer_id = self.choice_popup.as_ref()?.pointer_id;
        if event.id != pointer_id {
            return None;
        }
        match event.phase {
            TouchPhase::Move => {
                let scale = self.layout.scale;
                let changed = self
                    .choice_popup
                    .as_mut()
                    .is_some_and(|p| p.track(event.x, event.y, scale));
                Some(TouchOutcome {
                    haptic: changed,
                    haptic_hold: false,
                    needs_render: changed,
                    commands: Vec::new(),
                    next_tick_ms: None,
                })
            }
            TouchPhase::Up => {
                let popup = self.choice_popup.take()?;
                self.gesture.cancel_pointer(pointer_id);
                let mut commands = Vec::new();
                if let Some(chosen) = popup.highlighted {
                    match popup.kind {
                        ChoiceKind::KeyText => {
                            if let Some(item) = popup.items.get(chosen) {
                                self.apply_key_choice(&item.title, &mut commands);
                                self.gesture.reset_candidate_scroll();
                                self.candidates_dirty = true;
                            }
                        }
                        ChoiceKind::CatalogItem { is_symbol } => {
                            if let Some(item) = popup.items.get(chosen) {
                                record_catalog_use(self.session.user_dir(), &item.title);
                                if is_symbol {
                                    commands.extend(self.session.commit_symbol(&item.title));
                                    if matches!(
                                        self.panel,
                                        ActivePanel::Catalog {
                                            kind: CatalogKind::Symbols,
                                            locked: false,
                                            ..
                                        }
                                    ) {
                                        self.close_panel();
                                    }
                                } else {
                                    commands.extend(self.session.commit_text_raw(&item.title));
                                }
                                self.gesture.reset_candidate_scroll();
                                self.candidates_dirty = true;
                            }
                        }
                        ChoiceKind::Language => {
                            if let Some(&lang) = InputLanguage::ALL.get(chosen) {
                                commands.extend(self.choose_language(lang));
                                self.push_language_settings(&mut commands);
                            }
                        }
                        ChoiceKind::Candidate {
                            candidate_index,
                            sense_count,
                        } => {
                            if chosen < sense_count {
                                if let Some(cmd) =
                                    self.session.select_translation(candidate_index, chosen)
                                {
                                    commands.push(cmd);
                                }
                            } else if let Some(notice) =
                                self.session.forget_candidate(candidate_index)
                            {
                                commands.push(ShellCommand::ShowNotice(notice));
                            }
                            if matches!(self.panel, ActivePanel::CandidateGrid { .. }) {
                                if !self.session.is_composing()
                                    || self.session.candidates().is_empty()
                                {
                                    self.close_panel();
                                } else {
                                    self.refresh_panel_data();
                                }
                            }
                            self.gesture.reset_candidate_scroll();
                            self.candidates_dirty = true;
                        }
                    }
                }
                if self.candidates_dirty {
                    self.ensure_candidate_slots();
                }
                Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render: true,
                    commands,
                    next_tick_ms: self.gesture.next_tick_ms(event.time_ms),
                })
            }
            TouchPhase::Cancel => {
                self.choice_popup = None;
                self.gesture.cancel_pointer(pointer_id);
                Some(TouchOutcome {
                    haptic: false,
                    haptic_hold: false,
                    needs_render: true,
                    commands: Vec::new(),
                    next_tick_ms: self.gesture.next_tick_ms(event.time_ms),
                })
            }
            TouchPhase::Down => None,
        }
    }

    pub(in crate::keyboard) fn open_key_choice_popup(
        &mut self,
        pointer_id: u64,
        key_id: usize,
        down_x: f32,
        down_y: f32,
    ) -> bool {
        let Some(slot) = self.layout.keys.get(key_id).cloned() else {
            return false;
        };
        let scale = self.layout.scale;
        let canvas_w = self.layout.width_px as f32;
        let canvas_h = self.layout.height_px as f32;
        let cancel_below_y = slot.y + slot.height * 2.0;

        if matches!(slot.action, KeyAction::ToggleLanguage) {
            let items: Vec<ChoiceItem> = InputLanguage::ALL
                .iter()
                .map(|lang| ChoiceItem::simple(lang.title()))
                .collect();
            let initial = InputLanguage::ALL
                .iter()
                .position(|&lang| lang == self.session.language())
                .unwrap_or(0);
            let widths =
                measure_choice_widths(self.surface.painter_mut(), &items, &self.palette, scale);
            let max_w = widths.into_iter().fold(0.0_f32, f32::max);
            self.choice_popup = ActiveChoicePopup::build_vertical(
                pointer_id,
                ChoiceKind::Language,
                items,
                initial,
                max_w,
                slot.x + slot.width * 0.5,
                slot.y + slot.height * 0.5,
                slot.y,
                self.native_choice_popup,
                cancel_below_y,
                canvas_w,
                canvas_h,
                scale,
            );
            return self.choice_popup.is_some();
        }

        let (items, initial, centred) = match &slot.action {
            KeyAction::Letter {
                ch,
                flick: Some(hint),
            } if ch.is_ascii_alphabetic() => {
                let items = vec![
                    ChoiceItem::simple(ch.to_ascii_uppercase().to_string()),
                    ChoiceItem::simple(hint.clone()),
                    ChoiceItem::simple(ch.to_ascii_lowercase().to_string()),
                ];
                let initial = if self.gesture.config().long_press_upper {
                    0
                } else {
                    1
                };
                (items, initial, true)
            }
            KeyAction::Letter {
                ch,
                flick: Some(hint),
            } => {
                let items = vec![
                    ChoiceItem::simple(hint.clone()),
                    ChoiceItem::simple(ch.to_string()),
                ];
                (items, 0, true)
            }
            KeyAction::NineKeyDigit(digit) => {
                let (choices, initial): (Vec<String>, usize) = if *digit == '1' {
                    (
                        vec![
                            "1".to_owned(),
                            "@".to_owned(),
                            "-".to_owned(),
                            "_".to_owned(),
                            "/".to_owned(),
                        ],
                        0,
                    )
                } else {
                    let letters = nine_key_digit_letters(*digit);
                    let mut list: Vec<String> = letters
                        .chars()
                        .map(|c| c.to_ascii_lowercase().to_string())
                        .collect();
                    let digit_idx = list.len();
                    list.push(digit.to_string());
                    list.extend(letters.chars().map(|c| c.to_ascii_uppercase().to_string()));
                    (list, digit_idx)
                };
                let items = choices.into_iter().map(ChoiceItem::simple).collect();
                (items, initial, false)
            }
            KeyAction::StrokeKey { code, digit } => {
                let mut list = vec![digit.to_string()];
                if matches!(code, ':' | ';') {
                    list.push(code.to_string());
                }
                let items = list.into_iter().map(ChoiceItem::simple).collect();
                (items, 0, true)
            }
            KeyAction::PairKey {
                code: _,
                flick: Some(hint),
            } => {
                let letters: String = slot
                    .label
                    .chars()
                    .filter(|c| c.is_ascii_alphabetic())
                    .collect();
                let mut list: Vec<String> = letters
                    .chars()
                    .map(|c| c.to_ascii_lowercase().to_string())
                    .collect();
                let hint_idx = list.len();
                list.push(hint.clone());
                let upper_start = list.len();
                list.extend(letters.chars().map(|c| c.to_ascii_uppercase().to_string()));
                let initial = if self.gesture.config().long_press_upper && upper_start < list.len()
                {
                    upper_start
                } else {
                    hint_idx
                };
                let items = list.into_iter().map(ChoiceItem::simple).collect();
                (items, initial, false)
            }
            _ => return false,
        };

        let widths =
            measure_choice_widths(self.surface.painter_mut(), &items, &self.palette, scale);
        self.choice_popup = ActiveChoicePopup::build_horizontal(
            pointer_id,
            ChoiceKind::KeyText,
            items,
            Some(initial),
            &widths,
            down_x,
            down_y,
            slot.y,
            false,
            self.native_choice_popup,
            centred,
            false,
            cancel_below_y,
            canvas_w,
            canvas_h,
            scale,
        );
        self.choice_popup.is_some()
    }

    pub(in crate::keyboard) fn open_candidate_choice_popup(
        &mut self,
        pointer_id: u64,
        candidate_index: usize,
        down_x: f32,
    ) -> bool {
        let scale = self.layout.scale;
        let canvas_h = self.layout.height_px as f32;
        let strip_top = self.layout.strip_top_px();
        let strip_bottom = self.layout.strip_bottom_px();
        let (edge_y, place_below, cancel_below_y) = if self.native_choice_popup {
            (strip_top, false, strip_bottom + 24.0 * scale)
        } else {
            (strip_bottom, true, canvas_h - 4.0 * scale)
        };
        self.open_candidate_choice_popup_at(
            pointer_id,
            candidate_index,
            down_x,
            strip_top + self.layout.strip_height_px * 0.5,
            edge_y,
            place_below,
            cancel_below_y,
        )
    }

    pub(in crate::keyboard) fn open_grid_candidate_choice_popup(
        &mut self,
        pointer_id: u64,
        candidate_index: usize,
        down_x: f32,
        down_y: f32,
    ) -> bool {
        let scale = self.layout.scale;
        let canvas_h = self.layout.height_px as f32;
        let above_room = down_y - self.layout.strip_bottom_px();
        let (edge_y, place_below) = if above_room >= 56.0 * scale {
            ((down_y - 24.0 * scale).max(0.0), false)
        } else {
            ((down_y + 24.0 * scale).min(canvas_h), true)
        };
        self.open_candidate_choice_popup_at(
            pointer_id,
            candidate_index,
            down_x,
            down_y,
            edge_y,
            place_below,
            canvas_h + 40.0 * scale,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn open_candidate_choice_popup_at(
        &mut self,
        pointer_id: u64,
        candidate_index: usize,
        down_x: f32,
        down_y: f32,
        edge_y: f32,
        place_below: bool,
        cancel_below_y: f32,
    ) -> bool {
        if self.session.candidates().get(candidate_index).is_none() {
            return false;
        }
        let senses = self.session.candidate_senses(candidate_index);
        let sense_count = senses.len();
        let mut items: Vec<ChoiceItem> = senses
            .into_iter()
            .map(|(title, note, fresh)| ChoiceItem { title, note, fresh })
            .collect();
        if let Some((title, note)) = self.session.candidate_action_label(candidate_index) {
            items.push(ChoiceItem {
                title: title.to_owned(),
                note: note.to_owned(),
                fresh: false,
            });
        }
        if items.is_empty() {
            return false;
        }
        let forget_only = sense_count == 0;
        let scale = self.layout.scale;
        let canvas_w = self.layout.width_px as f32;
        let canvas_h = self.layout.height_px as f32;
        let widths =
            measure_choice_widths(self.surface.painter_mut(), &items, &self.palette, scale);
        self.choice_popup = ActiveChoicePopup::build_horizontal(
            pointer_id,
            ChoiceKind::Candidate {
                candidate_index,
                sense_count,
            },
            items,
            if forget_only { None } else { Some(0) },
            &widths,
            down_x,
            down_y,
            edge_y,
            place_below,
            self.native_choice_popup,
            false,
            forget_only,
            cancel_below_y,
            canvas_w,
            canvas_h,
            scale,
        );
        self.choice_popup.is_some()
    }
}
