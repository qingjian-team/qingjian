//! 面板点按的分派，以及候选网格、键盘选择、符号面板与编辑板的点按。

mod clipboard;
mod function;

use crate::keyboard::MobileKeyboard;
use crate::panel::{ActivePanel, CatalogKind, PanelHit, record_catalog_use};
use crate::session::{EditAction, InputLanguage, ShellCommand};

impl MobileKeyboard {
    pub(in crate::keyboard) fn apply_panel_hit(
        &mut self,
        hit: PanelHit,
        commands: &mut Vec<ShellCommand>,
    ) {
        let Some(hit) = self.apply_layout_panel_hit(hit, commands) else {
            return;
        };
        let Some(hit) = self.apply_function_panel_hit(hit, commands) else {
            return;
        };
        let Some(hit) = self.apply_clipboard_panel_hit(hit, commands) else {
            return;
        };
        match hit {
            PanelHit::VoiceCancel => {
                commands.push(ShellCommand::VoiceCancel);
            }
            PanelHit::VoiceFinish { act, hide } => {
                let _ = self.set_voice_recognizing(true);
                commands.push(ShellCommand::VoiceFinish { act, hide });
            }
            // 其余分支已在上面三组里处理完
            _ => {}
        }
    }

    /// 候选网格、键盘选择、符号与表情面板、编辑板里的点按；不是这几块的原样交还。
    pub(in crate::keyboard) fn apply_layout_panel_hit(
        &mut self,
        hit: PanelHit,
        commands: &mut Vec<ShellCommand>,
    ) -> Option<PanelHit> {
        match hit {
            PanelHit::Close => {
                self.close_panel();
            }
            PanelHit::SetSingleChars(single) => {
                if self.session.single_chars() != single {
                    self.session.toggle_single_chars();
                    self.candidates_dirty = true;
                    if let ActivePanel::CandidateGrid { scroll_y, .. } = &mut self.panel {
                        *scroll_y = 0.0;
                    }
                    self.refresh_panel_data();
                }
            }
            PanelHit::PreviousCandidateBatch | PanelHit::NextCandidateBatch => {
                let forward = hit == PanelHit::NextCandidateBatch;
                if self.session.turn_candidate_batch(forward) {
                    self.candidates_dirty = true;
                    if let ActivePanel::CandidateGrid { scroll_y, .. } = &mut self.panel {
                        *scroll_y = 0.0;
                    }
                    self.refresh_panel_data();
                }
            }
            PanelHit::SelectCandidate(index) => {
                commands.extend(self.session.select_candidate(index));
                self.gesture.reset_candidate_scroll();
                self.candidates_dirty = true;
                if !self.session.is_composing() || self.session.candidates().is_empty() {
                    self.close_panel();
                } else {
                    if let ActivePanel::CandidateGrid { scroll_y, .. } = &mut self.panel {
                        *scroll_y = 0.0;
                    }
                    self.refresh_panel_data();
                }
            }
            PanelHit::Backspace => {
                self.apply_panel_backspace(false, commands);
            }
            PanelHit::Clear => {
                self.session.clear();
                self.candidates_dirty = true;
                self.close_panel();
            }
            PanelHit::PickMode(mode) => {
                let lang_changed = self.session.language() != InputLanguage::Chinese;
                if lang_changed {
                    commands.extend(self.choose_language(InputLanguage::Chinese));
                }
                commands.extend(self.set_mode(mode));
                if let Some(layout_name) = mode.setting_value() {
                    commands.push(ShellCommand::SetSetting {
                        key: "layout".to_owned(),
                        value: layout_name.to_owned(),
                    });
                }
                if lang_changed {
                    self.push_language_settings(commands);
                }
                self.close_panel();
            }
            PanelHit::PickEnglish => {
                commands.extend(self.choose_language(InputLanguage::English));
                self.push_language_settings(commands);
                self.close_panel();
            }
            PanelHit::PickJapanese => {
                commands.extend(self.choose_language(InputLanguage::Japanese));
                self.push_language_settings(commands);
                self.close_panel();
            }
            PanelHit::SelectCategory(idx) => {
                if let ActivePanel::Catalog {
                    kind,
                    locked,
                    tab_scroll,
                    ..
                } = self.panel
                {
                    match kind {
                        CatalogKind::Symbols => self.last_symbol_category = idx,
                        CatalogKind::Emoji => self.last_emoji_category = idx,
                    }
                    self.panel = ActivePanel::Catalog {
                        kind,
                        category_idx: idx,
                        scroll_y: 0.0,
                        max_scroll_y: 0.0,
                        locked,
                        tab_scroll,
                        swipe_dx: 0.0,
                        pressed_cell: None,
                    };
                    self.refresh_panel_data();
                }
            }
            PanelHit::ToggleCatalogLock => {
                if let ActivePanel::Catalog { locked, .. } = &mut self.panel {
                    *locked = !*locked;
                    self.catalog_locked = *locked;
                }
            }
            PanelHit::CommitItem(item) => {
                match self.panel {
                    ActivePanel::Catalog { kind, locked, .. } => {
                        let symbols_pinned = kind == CatalogKind::Symbols
                            && (self.pin_common_symbols || !self.custom_common_symbols.is_empty());
                        if !symbols_pinned {
                            record_catalog_use(self.session.user_dir(), &item);
                        }
                        if kind == CatalogKind::Symbols {
                            commands.extend(self.session.commit_symbol(&item));
                            if !locked {
                                self.close_panel();
                            }
                        } else {
                            commands.extend(self.session.commit_text_raw(&item));
                        }
                    }
                    ActivePanel::Clipboard { .. } => {
                        commands.extend(self.session.commit_text_raw(&item));
                        self.close_panel();
                    }
                    _ => {
                        commands.extend(self.session.commit_text_raw(&item));
                    }
                }
                self.candidates_dirty = true;
            }
            PanelHit::ToggleSelecting => {
                if let ActivePanel::Edit { selecting, .. } = &mut self.panel {
                    *selecting = !*selecting;
                }
            }
            PanelHit::EditAction(action) => {
                if matches!(
                    action,
                    EditAction::Copy | EditAction::Cut | EditAction::Paste
                ) && let ActivePanel::Edit { selecting, .. } = &mut self.panel
                {
                    *selecting = false;
                }
                commands.push(ShellCommand::Edit(action));
            }
            other => return Some(other),
        }
        None
    }
}
