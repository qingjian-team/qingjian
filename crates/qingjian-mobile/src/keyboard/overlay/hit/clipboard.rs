//! 剪贴板、常用语与拆词面板里的点按。

use crate::keyboard::MobileKeyboard;
use crate::panel::{
    ActivePanel, PanelHit, clear_clip_entries, move_phrase_to_top, remove_clip_entry,
    remove_phrase_entry, save_clip_as_phrase,
};
use crate::session::ShellCommand;

impl MobileKeyboard {
    /// 剪贴板、常用语与拆词面板里的点按；不是这几块的原样交还。
    pub(in crate::keyboard) fn apply_clipboard_panel_hit(
        &mut self,
        hit: PanelHit,
        commands: &mut Vec<ShellCommand>,
    ) -> Option<PanelHit> {
        match hit {
            PanelHit::ClipboardSwitchTab(next_tab) => {
                if let ActivePanel::Clipboard {
                    tab,
                    expanded,
                    clear_armed,
                    scroll_y,
                    swipe_index,
                    swipe_offset_px,
                    ..
                } = &mut self.panel
                {
                    *tab = next_tab.min(1);
                    *expanded = None;
                    *clear_armed = false;
                    *scroll_y = 0.0;
                    *swipe_index = None;
                    *swipe_offset_px = 0.0;
                    self.refresh_panel_data();
                }
            }
            PanelHit::ClipboardClearTap => {
                if self.clipboard_cache.clips.is_empty() {
                    if let ActivePanel::Clipboard { clear_armed, .. } = &mut self.panel {
                        *clear_armed = false;
                    }
                    return None;
                }
                let confirmed = if let ActivePanel::Clipboard { clear_armed, .. } = &mut self.panel
                {
                    if *clear_armed {
                        *clear_armed = false;
                        true
                    } else {
                        *clear_armed = true;
                        false
                    }
                } else {
                    false
                };
                if confirmed && clear_clip_entries(self.session.user_dir()) {
                    if let ActivePanel::Clipboard {
                        expanded, scroll_y, ..
                    } = &mut self.panel
                    {
                        *expanded = None;
                        *scroll_y = 0.0;
                    }
                    commands.push(ShellCommand::ClipboardChanged);
                    self.refresh_panel_data();
                }
            }
            PanelHit::PhraseAdd => {
                let group = if let ActivePanel::Clipboard { group_idx, .. } = &self.panel {
                    self.clipboard_cache
                        .groups
                        .get(*group_idx)
                        .cloned()
                        .unwrap_or_else(|| qingjian_learning::DEFAULT_GROUP.to_owned())
                } else {
                    qingjian_learning::DEFAULT_GROUP.to_owned()
                };
                commands.push(ShellCommand::EditPhrase { index: None, group });
            }
            PanelHit::PhraseEdit(global_idx) => {
                let group = self
                    .clipboard_cache
                    .phrases
                    .iter()
                    .find(|p| p.global_index == global_idx)
                    .map(|p| p.group.clone())
                    .unwrap_or_else(|| qingjian_learning::DEFAULT_GROUP.to_owned());
                commands.push(ShellCommand::EditPhrase {
                    index: Some(global_idx),
                    group,
                });
            }
            PanelHit::ClipEdit(idx) => {
                if let Some(clip) = self.clipboard_cache.clips.get(idx) {
                    commands.push(ShellCommand::EditClip {
                        index: idx,
                        text: clip.text.clone(),
                    });
                }
            }
            PanelHit::ClipCommitImage(path) => {
                commands.push(ShellCommand::CommitImage(path));
                self.close_panel();
            }
            PanelHit::ClipSaveImage(path) => {
                commands.push(ShellCommand::SaveImage(path));
            }
            PanelHit::ClipboardToggleExpand(idx) => {
                if let ActivePanel::Clipboard {
                    expanded,
                    clear_armed,
                    ..
                } = &mut self.panel
                {
                    *clear_armed = false;
                    *expanded = if *expanded == Some(idx) {
                        None
                    } else {
                        Some(idx)
                    };
                    self.refresh_panel_data();
                }
            }
            PanelHit::ClipSavePhrase(idx) => {
                let target_group = self.last_phrase_group.clone();
                if let Some(clip) = self.clipboard_cache.clips.get(idx).cloned()
                    && save_clip_as_phrase(self.session.user_dir(), &clip.text, &target_group)
                {
                    self.session.reload_phrases();
                    if let ActivePanel::Clipboard { expanded, .. } = &mut self.panel {
                        *expanded = None;
                    }
                    commands.push(ShellCommand::ShowNotice(format!(
                        "已加入常用语「{target_group}」"
                    )));
                    self.refresh_panel_data();
                }
            }
            PanelHit::ClipOpenPieces(idx) => {
                if let Some(clip) = self.clipboard_cache.clips.get(idx)
                    && !clip.text.is_empty()
                {
                    let pieces = self.session.text_pieces(&clip.text);
                    if !pieces.is_empty() {
                        self.set_panel(ActivePanel::pieces(pieces));
                    }
                }
            }
            PanelHit::ClipDelete(idx) => {
                if remove_clip_entry(self.session.user_dir(), idx) {
                    if let ActivePanel::Clipboard { expanded, .. } = &mut self.panel {
                        *expanded = None;
                    }
                    commands.push(ShellCommand::ClipboardChanged);
                    self.refresh_panel_data();
                }
            }
            PanelHit::PhraseSelectGroup(gi) => {
                if let Some(name) = self.clipboard_cache.groups.get(gi) {
                    self.last_phrase_group = name.clone();
                }
                if let ActivePanel::Clipboard {
                    group_idx,
                    expanded,
                    scroll_y,
                    ..
                } = &mut self.panel
                {
                    *group_idx = gi;
                    *expanded = None;
                    *scroll_y = 0.0;
                    self.refresh_panel_data();
                }
            }
            PanelHit::PhraseMoveTop(global_idx) => {
                if move_phrase_to_top(self.session.user_dir(), global_idx) {
                    self.session.reload_phrases();
                    if let ActivePanel::Clipboard { expanded, .. } = &mut self.panel {
                        *expanded = None;
                    }
                    self.refresh_panel_data();
                }
            }
            PanelHit::PhraseDelete(global_idx) => {
                if remove_phrase_entry(self.session.user_dir(), global_idx) {
                    self.session.reload_phrases();
                    if let ActivePanel::Clipboard { expanded, .. } = &mut self.panel {
                        *expanded = None;
                    }
                    self.refresh_panel_data();
                }
            }
            PanelHit::PiecesBack => {
                let chosen = self.selected_pieces_text();
                self.open_clipboard_panel(false);
                if !chosen.is_empty() {
                    commands.extend(self.session.commit_text_raw(&chosen));
                    self.candidates_dirty = true;
                }
            }
            PanelHit::PiecesToggleChip(idx) => {
                if let ActivePanel::Pieces { selected, .. } = &mut self.panel
                    && let Some(flag) = selected.get_mut(idx)
                {
                    *flag = !*flag;
                }
                self.sync_pieces_preview();
            }
            PanelHit::PiecesToggleAll => {
                if let ActivePanel::Pieces { selected, .. } = &mut self.panel {
                    let next = !selected.iter().all(|&s| s);
                    selected.fill(next);
                }
                self.sync_pieces_preview();
            }
            PanelHit::PiecesCopy => {
                let chosen = self.selected_pieces_text();
                if !chosen.is_empty() {
                    commands.push(ShellCommand::CopyToClipboard(chosen));
                }
                self.close_panel();
            }
            PanelHit::PiecesDone => {
                let chosen = self.selected_pieces_text();
                self.close_panel();
                if !chosen.is_empty() {
                    commands.extend(self.session.commit_text_raw(&chosen));
                    self.candidates_dirty = true;
                }
            }
            other => return Some(other),
        }
        None
    }
}
