//! 对列表里一条的操作：粘贴、复制、编辑、删除与存为常用语。

use bamboo_slip::TextEdit;
use qingjian_clipboard::{ClipKind, DEFAULT_PHRASE_GROUP};

use super::editing::{EditTarget, Editing};
use super::menu::{
    CLIP_MENU_DELETE, CLIP_MENU_SAVE_PHRASE, MENU_COPY, MENU_EDIT, MENU_PASTE, PHRASE_MENU_DELETE,
};
use super::tab::PanelTab;
use super::{ClipboardApp, now_millis};
use crate::system::{self, Payload};

impl ClipboardApp {
    /// 这一条要写回系统剪贴板的内容；历史条目顺手挪到最前，常用语不动历史与排序。
    fn take_payload(&mut self, index: usize) -> Option<Payload> {
        match self.tab {
            PanelTab::Clip(_) => {
                let item = self.items.get(index)?;
                let formats = self
                    .store
                    .formats(&item.id)
                    .inspect_err(|error| tracing::warn!(%error, "clipboard formats read failed"))
                    .ok()?;
                let payload = Payload {
                    kind: item.kind,
                    text: item.text.clone(),
                    formats,
                };
                if let Err(error) = self.store.touch(&item.id, now_millis()) {
                    tracing::warn!(%error, "clipboard touch failed");
                }
                self.link.changed();
                Some(payload)
            }
            PanelTab::Phrases => {
                let phrase = self.phrases.get(index)?;
                Some(Payload {
                    kind: ClipKind::Text,
                    text: phrase.text.clone(),
                    formats: Vec::new(),
                })
            }
        }
    }

    pub(super) fn paste(&mut self, index: usize) {
        if let Some(payload) = self.take_payload(index) {
            system::paste(payload, self.target);
            self.hide();
        }
    }

    pub(super) fn copy(&mut self, index: usize) {
        if let Some(payload) = self.take_payload(index) {
            system::copy(payload, self.target);
            self.hide();
        }
    }

    pub(super) fn start_new_phrase(&mut self) {
        self.menu = None;
        self.editing = Some(Editing {
            target: EditTarget::NewPhrase,
            text: TextEdit::multiline(""),
        });
    }

    pub(super) fn pick_menu(&mut self, pick: usize) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        match self.tab {
            PanelTab::Clip(_) => self.pick_clip_menu(menu.index, pick),
            PanelTab::Phrases => self.pick_phrase_menu(menu.index, pick),
        }
    }

    fn pick_clip_menu(&mut self, index: usize, pick: usize) {
        let Some(item) = self.items.get(index) else {
            return;
        };
        match pick {
            MENU_PASTE => self.paste(index),
            MENU_COPY => self.copy(index),
            MENU_EDIT if item.kind.editable() => {
                self.editing = Some(Editing {
                    target: EditTarget::Clip(item.id.clone()),
                    text: TextEdit::multiline(item.text.clone()),
                });
            }
            CLIP_MENU_SAVE_PHRASE if item.kind.editable() => {
                if let Err(error) =
                    self.store
                        .add_phrase(&item.text, DEFAULT_PHRASE_GROUP, "", now_millis())
                {
                    tracing::warn!(%error, "phrase save from clipboard item failed");
                }
            }
            CLIP_MENU_DELETE => {
                let id = item.id.clone();
                if let Err(error) = self.store.delete(&id, now_millis()) {
                    tracing::warn!(%error, "clipboard delete failed");
                }
                self.link.changed();
                self.thumbnails.remove(&id);
                let selected = self.selected;
                self.reload();
                self.selected = selected.min(self.active_len().saturating_sub(1));
            }
            _ => {}
        }
    }

    fn pick_phrase_menu(&mut self, index: usize, pick: usize) {
        let Some(phrase) = self.phrases.get(index) else {
            return;
        };
        match pick {
            MENU_PASTE => self.paste(index),
            MENU_COPY => self.copy(index),
            MENU_EDIT => {
                self.editing = Some(Editing {
                    target: EditTarget::Phrase {
                        id: phrase.id.clone(),
                        group: phrase.group.clone(),
                        code: phrase.code.clone(),
                    },
                    text: TextEdit::multiline(phrase.text.clone()),
                });
            }
            PHRASE_MENU_DELETE => {
                let id = phrase.id.clone();
                if let Err(error) = self.store.delete_phrase(&id) {
                    tracing::warn!(%error, "phrase delete failed");
                }
                let selected = self.selected;
                self.reload();
                self.selected = selected.min(self.active_len().saturating_sub(1));
            }
            _ => {}
        }
    }

    pub(super) fn save_edit(&mut self) {
        let blank_phrase = self.editing.as_ref().is_some_and(|editing| {
            matches!(
                editing.target,
                EditTarget::NewPhrase | EditTarget::Phrase { .. }
            ) && editing.text.text().trim().is_empty()
        });
        if blank_phrase {
            return;
        }
        let Some(editing) = self.editing.take() else {
            return;
        };
        match editing.target {
            EditTarget::Clip(id) => {
                if let Err(error) = self.store.edit_text(&id, editing.text.text(), now_millis()) {
                    tracing::warn!(%error, "clipboard edit failed");
                }
                self.link.changed();
            }
            EditTarget::NewPhrase => {
                if let Err(error) = self.store.add_phrase(
                    editing.text.text(),
                    DEFAULT_PHRASE_GROUP,
                    "",
                    now_millis(),
                ) {
                    tracing::warn!(%error, "phrase add failed");
                }
            }
            EditTarget::Phrase { id, group, code } => {
                if let Err(error) =
                    self.store
                        .update_phrase(&id, editing.text.text(), &group, &code, now_millis())
                {
                    tracing::warn!(%error, "phrase update failed");
                }
            }
        }
        self.reload();
    }
}
