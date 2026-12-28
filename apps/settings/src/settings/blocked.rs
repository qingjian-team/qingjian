//! 屏蔽词页的数据管理：行内新增/编辑、搜索、50 步增量撤销、与 `.tsv` / `.txt` 导入导出。
//! 数据存在配置同目录的 `blocked-words.tsv`，与导出的文件同一种格式。

use std::collections::HashSet;

use bamboo_slip::{TableEvent, TextEdit};
use qingjian_core::BlockedWord;
use qingjian_platform::{
    Config, blocked_words_path, format_blocked_words, load_blocked_words, parse_blocked_words,
};

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Popup};
use crate::stats::group_digits;
use crate::system::file_stamp::file_stamp;

/// 正在行内新增或编辑的一条屏蔽词（`index: None` 时为插在最上面的临时空行，`id` 为 0）。
#[derive(Debug, Clone)]
pub struct BlockedInlineEdit {
    pub index: Option<usize>,

    pub id: u64,

    pub error: Option<String>,

    /// 每开始编辑、每没存成一次都换一个没用过的数：光标放到输入框。
    pub focus_epoch: u64,
}

/// 屏蔽词表格的一步增量撤销记录。
#[derive(Debug, Clone)]
pub enum BlockedUndo {
    RestoreDeleted(Vec<(usize, BlockedWord)>),

    RemoveInserted(Vec<usize>),

    Replace { index: usize, previous: BlockedWord },
}

impl Settings {
    /// 按搜索词筛选屏蔽词，返回 `config.blocked_words` 下标；完全匹配排最前。
    pub fn matching_blocked_indices(&self) -> Vec<usize> {
        let query = self
            .fields
            .get(&FieldId::BlockedSearch)
            .map(|edit| edit.text().trim())
            .unwrap_or_default();
        if query.is_empty() {
            return (0..self.config.blocked_words.len()).collect();
        }
        let needle = query.to_lowercase();
        let mut exact = Vec::new();
        let mut contains = Vec::new();
        for (index, word) in self.config.blocked_words.iter().enumerate() {
            let lower = word.text.to_lowercase();
            if lower == needle {
                exact.push(index);
            } else if lower.contains(&needle) {
                contains.push(index);
            }
        }
        exact.extend(contains);
        exact
    }

    pub fn matching_blocked_ids(&self, matched: &[usize]) -> Vec<u64> {
        matched
            .iter()
            .filter_map(|&index| self.blocked_ids.get(index).copied())
            .collect()
    }

    pub(super) fn handle_blocked_table(&mut self, event: TableEvent) {
        let matched = self.matching_blocked_indices();
        let ids = self.matching_blocked_ids(&matched);
        // 有新增空行在最上面时，表格视觉下标比 matched 多 1
        let offset = usize::from(
            self.blocked_edit
                .as_ref()
                .is_some_and(|e| e.index.is_none()),
        );
        let to_matched = |vis: usize| vis.checked_sub(offset);
        match event {
            TableEvent::ClickRow { index, modifiers } => {
                if let Some(m) = to_matched(index) {
                    self.blocked_table.click(&ids, m, modifiers);
                }
            }
            TableEvent::ToggleRowSelect { index, modifiers } => {
                if let Some(m) = to_matched(index) {
                    self.blocked_table.toggle_select(&ids, m, modifiers);
                }
            }
            TableEvent::ToggleSelectAll => {
                self.blocked_table.toggle_select_all(&ids);
            }
            TableEvent::DoubleClickRow { index, .. } => {
                if let Some(m) = to_matched(index)
                    && let Some(&real) = matched.get(m)
                {
                    self.start_blocked_edit(Some(real));
                }
            }
            TableEvent::RowAction(index) => {
                if let Some(m) = to_matched(index)
                    && let (Some(&id), Some(&real)) = (ids.get(m), matched.get(m))
                {
                    self.menu = Some(Popup::BlockedRow(id, real));
                }
            }
            TableEvent::DeleteRow(index) => {
                if let Some(m) = to_matched(index)
                    && let Some(&real) = matched.get(m)
                {
                    self.delete_blocked(&[real]);
                }
            }
            TableEvent::KeyStep { delta, shift } => {
                self.blocked_table.step(&ids, delta, shift);
            }
            TableEvent::SelectAll => self.blocked_table.select_all(&ids),
            TableEvent::ClearSelection => self.blocked_table.clear(),
            TableEvent::OpenSelected => {
                let picked = self.blocked_table.selected_indices(&ids);
                if picked.len() == 1
                    && let Some(&real) = matched.get(picked[0])
                {
                    self.start_blocked_edit(Some(real));
                }
            }
            TableEvent::DeleteSelected => {
                let real: Vec<usize> = self
                    .blocked_table
                    .selected_indices(&ids)
                    .into_iter()
                    .filter_map(|vis| matched.get(vis).copied())
                    .collect();
                self.request_delete_blocked(real);
            }
            TableEvent::Undo => self.undo_blocked(),
            TableEvent::ToggleRowEnabled(_) | TableEvent::BatchEnable(_) => {}
        }
    }

    pub(super) fn start_blocked_edit(&mut self, index: Option<usize>) {
        self.menu = None;
        // 双击正在编辑的那一行（输入框旁边的空白）不重来，已经打的字还在
        if index.is_some() && self.blocked_edit.as_ref().map(|edit| edit.index) == Some(index) {
            return;
        }
        let focus_epoch = self.alloc_row_id();
        let (edit, initial) = match index {
            Some(real) => {
                let Some(word) = self.config.blocked_words.get(real).cloned() else {
                    return;
                };
                let id = self.blocked_ids.get(real).copied().unwrap_or(0);
                (
                    BlockedInlineEdit {
                        index: Some(real),
                        id,
                        error: None,
                        focus_epoch,
                    },
                    word.text,
                )
            }
            None => {
                self.fields
                    .insert(FieldId::BlockedSearch, TextEdit::new(String::new()));
                self.blocked_table.clear();
                self.blocked_table.scroll_to(0);
                (
                    BlockedInlineEdit {
                        index: None,
                        id: 0,
                        error: None,
                        focus_epoch,
                    },
                    String::new(),
                )
            }
        };
        self.fields
            .insert(FieldId::BlockedWord, TextEdit::new(initial).select_all());
        self.blocked_edit = Some(edit);
    }

    /// 正在编辑的那一行现在的匹配方式；新增的缺省只挡这个词。
    pub fn blocked_edit_exact(&self) -> bool {
        self.blocked_edit
            .as_ref()
            .and_then(|edit| edit.index)
            .and_then(|index| self.config.blocked_words.get(index))
            .is_none_or(|word| word.exact)
    }

    pub(super) fn cancel_blocked_inline(&mut self) {
        self.blocked_edit = None;
        self.fields.remove(&FieldId::BlockedWord);
    }

    /// 这一行存不了：留在编辑状态、显示原因，光标回到输入框。
    fn refuse_blocked_inline(&mut self, error: String) {
        let epoch = self.alloc_row_id();
        if let Some(active) = self.blocked_edit.as_mut() {
            active.error = Some(error);
            active.focus_epoch = epoch;
        }
    }

    pub(super) fn commit_blocked_inline(&mut self) {
        let Some(edit) = self.blocked_edit.clone() else {
            return;
        };
        let exact = self.blocked_edit_exact();
        let typed = self
            .fields
            .get(&FieldId::BlockedWord)
            .and_then(|field| BlockedWord::exact(field.text()));
        let Some(word) = typed.map(|word| BlockedWord { exact, ..word }) else {
            self.cancel_blocked_inline();
            return;
        };
        // 整份写回之前先跟上配置（候选右键可能刚加过一个），正在改的那个按词找回现在的下标
        let editing = edit
            .index
            .and_then(|index| self.config.blocked_words.get(index).cloned());
        self.refresh_blocked();
        let blocked = &self.config.blocked_words;
        let index = editing.and_then(|old| blocked.iter().position(|word| *word == old));
        if edit.index.is_some() && index.is_none() {
            self.cancel_blocked_inline();
            return;
        }
        let duplicate = self
            .config
            .blocked_words
            .iter()
            .enumerate()
            .any(|(i, existing)| index != Some(i) && existing.text == word.text);
        if duplicate {
            self.refuse_blocked_inline(tr_args("blocked.duplicate", &[("word", &word.text)]));
            return;
        }
        let mut words = self.config.blocked_words.clone();
        let undo = match index {
            Some(index) => {
                if words.get(index).is_some_and(|old| old == &word) {
                    self.cancel_blocked_inline();
                    return;
                }
                let previous = words[index].clone();
                words[index] = word;
                BlockedUndo::Replace { index, previous }
            }
            None => {
                words.insert(0, word);
                BlockedUndo::RemoveInserted(vec![0])
            }
        };
        if let Err(error) = self.write_blocked(&words) {
            self.refuse_blocked_inline(error);
            return;
        }
        if index.is_none() {
            let id = self.alloc_row_id();
            self.blocked_ids.insert(0, id);
        }
        self.blocked_undo.push(undo, None);
        self.cancel_blocked_inline();
    }

    /// 改一条的匹配方式，可以撤销。
    pub(super) fn set_blocked_exact(&mut self, index: usize, exact: bool) {
        let Some(previous) = self.config.blocked_words.get(index).cloned() else {
            return;
        };
        // 整份写回之前先跟上配置，按词找回现在的下标
        self.refresh_blocked();
        let mut words = self.config.blocked_words.clone();
        let Some(index) = words.iter().position(|word| *word == previous) else {
            return;
        };
        if previous.exact == exact {
            return;
        }
        words[index].exact = exact;
        if let Err(error) = self.write_blocked(&words) {
            self.blocked_undo.set_notice(error);
            return;
        }
        self.blocked_undo
            .push(BlockedUndo::Replace { index, previous }, None);
    }

    pub(super) fn request_delete_blocked(&mut self, indices: Vec<usize>) {
        if indices.is_empty() {
            return;
        }
        if indices.len() == 1 {
            self.delete_blocked(&indices);
        } else {
            self.blocked_delete_confirm = Some(indices);
        }
    }

    pub(super) fn confirm_delete_blocked(&mut self) {
        if let Some(indices) = self.blocked_delete_confirm.take() {
            self.delete_blocked(&indices);
        }
    }

    pub(super) fn delete_blocked(&mut self, indices: &[usize]) {
        let mut sorted: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&i| i < self.config.blocked_words.len())
            .collect();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.is_empty() {
            return;
        }
        let removed: Vec<(usize, BlockedWord)> = sorted
            .iter()
            .map(|&index| (index, self.config.blocked_words[index].clone()))
            .collect();
        // 写盘前重读配置，保留设置窗口开着时候选右键刚加入的新屏蔽词
        self.refresh_blocked();
        let mut words = self.config.blocked_words.clone();
        let mut ids = self.blocked_ids.clone();
        for (_, word) in &removed {
            if let Some(pos) = words.iter().position(|existing| existing == word) {
                words.remove(pos);
                if pos < ids.len() {
                    ids.remove(pos);
                }
            }
        }
        if let Err(error) = self.write_blocked(&words) {
            self.blocked_undo.set_notice(error);
            return;
        }
        self.blocked_ids = ids;
        self.blocked_table.clear();
        let notice = if removed.len() == 1 {
            tr_args("common.deleted_one", &[("name", &removed[0].1.text)])
        } else {
            tr_args(
                "common.deleted",
                &[("n", &group_digits(removed.len() as u64))],
            )
        };
        self.blocked_undo
            .push(BlockedUndo::RestoreDeleted(removed), Some(notice));
    }

    pub(super) fn undo_blocked(&mut self) {
        if !self.blocked_undo.can_undo() {
            return;
        }
        let disk = load_blocked_words(&self.path);
        if disk != self.config.blocked_words {
            self.set_loaded_blocked(disk);
            self.blocked_undo.clear();
            self.blocked_undo
                .set_notice(tr("phrases.changed_elsewhere"));
            return;
        }
        let Some(patch) = self.blocked_undo.pop(tr("table.undone")) else {
            return;
        };
        let mut words = self.config.blocked_words.clone();
        let mut ids = self.blocked_ids.clone();
        match patch {
            BlockedUndo::RestoreDeleted(mut items) => {
                items.sort_by_key(|(index, _)| *index);
                for (index, word) in items {
                    let pos = index.min(words.len());
                    words.insert(pos, word);
                    let id = self.alloc_row_id();
                    ids.insert(pos.min(ids.len()), id);
                }
            }
            BlockedUndo::RemoveInserted(mut indices) => {
                indices.sort_unstable();
                indices.dedup();
                for index in indices.into_iter().rev() {
                    if index < words.len() {
                        words.remove(index);
                    }
                    if index < ids.len() {
                        ids.remove(index);
                    }
                }
            }
            BlockedUndo::Replace { index, previous } => {
                if index < words.len() {
                    words[index] = previous;
                }
            }
        }
        if let Err(error) = self.write_blocked(&words) {
            self.blocked_undo.set_notice(error);
            return;
        }
        self.blocked_ids = ids;
        self.blocked_table.clear();
    }

    /// 导入屏蔽词（`.tsv` 或一行一个词的 `.txt`），合并去重并支持撤销。
    pub(super) fn import_blocked(&mut self) {
        let Some(source) = self
            .file_dialog()
            .set_title(tr("blocked.import_title"))
            .add_filter(tr("words.blocked"), &["tsv", "txt"])
            .add_filter(tr("import.all_files"), &["*"])
            .pick_file()
        else {
            return;
        };
        let text = match std::fs::read_to_string(&source) {
            Ok(text) => text,
            Err(error) => {
                self.blocked_undo
                    .set_notice(tr_args("phrases.cant_read", &[("error", &error)]));
                return;
            }
        };
        let incoming = parse_blocked_words(&text);
        self.refresh_blocked();
        let mut words = self.config.blocked_words.clone();
        let before_len = words.len();
        let mut existing = 0usize;
        let known: HashSet<String> = words.iter().map(|word| word.text.clone()).collect();
        for word in incoming {
            if known.contains(&word.text) {
                existing += 1;
            } else {
                words.push(word);
            }
        }
        let added = words.len() - before_len;
        if added > 0 {
            if let Err(error) = self.write_blocked(&words) {
                self.blocked_undo.set_notice(error);
                return;
            }
            let inserted: Vec<usize> = (before_len..words.len()).collect();
            for _ in 0..inserted.len() {
                let id = self.alloc_row_id();
                self.blocked_ids.push(id);
            }
            let notice = if existing > 0 {
                tr_args(
                    "common.merged",
                    &[
                        ("n", &group_digits(added as u64)),
                        ("existing", &group_digits(existing as u64)),
                    ],
                )
            } else {
                tr_args("phrases.added", &[("n", &group_digits(added as u64))])
            };
            self.blocked_undo
                .push(BlockedUndo::RemoveInserted(inserted), Some(notice));
        } else {
            let notice = tr_args(
                "common.merged",
                &[("n", &"0"), ("existing", &group_digits(existing as u64))],
            );
            self.blocked_undo.set_notice(notice);
        }
    }

    /// 导出全部屏蔽词为 UTF-8 单列 `.tsv`（首行带文件标识）。
    pub(super) fn export_blocked(&mut self) {
        let words = &self.config.blocked_words;
        if words.is_empty() {
            self.blocked_undo
                .set_notice(tr("blocked.nothing_to_export"));
            return;
        }
        let name = tr_args(
            "blocked.export_name",
            &[("date", &jiff::ZonedDateTime::now().date())],
        );
        let Some(target) = self
            .file_dialog()
            .set_title(tr("blocked.export_title"))
            .set_file_name(&name)
            .add_filter(tr("words.blocked"), &["tsv"])
            .save_file()
        else {
            return;
        };
        let content = format_blocked_words(words);
        let notice = match std::fs::write(&target, content) {
            Ok(()) => tr_args(
                "phrases.exported",
                &[
                    ("n", &group_digits(words.len() as u64)),
                    ("path", &target.display()),
                ],
            ),
            Err(error) => tr_args("phrases.cant_write", &[("error", &error)]),
        };
        self.blocked_undo.set_notice(notice);
    }

    /// 屏蔽词文件变过就重读：设置窗口开着时，候选右键可能刚加过一个。
    pub(super) fn refresh_blocked(&mut self) {
        // 先取戳再读：读的途中又变了的，下次对不上会再读
        let stamp = file_stamp(&blocked_words_path(&self.path));
        if stamp == self.blocked_stamp {
            return;
        }
        self.blocked_stamp = stamp;
        let disk = load_blocked_words(&self.path);
        if disk != self.config.blocked_words {
            self.set_loaded_blocked(disk);
        }
    }

    /// 换成文件里读来的；撤销记录按下标记，列表换了就对不上，一并作废。
    fn set_loaded_blocked(&mut self, loaded: Vec<BlockedWord>) {
        self.blocked_undo.clear();
        self.config.blocked_words = loaded;
        self.blocked_ids = (0..self.config.blocked_words.len())
            .map(|_| self.alloc_row_id())
            .collect();
        self.blocked_table.clear();
    }

    fn write_blocked(&mut self, words: &[BlockedWord]) -> Result<(), String> {
        Config::set_blocked_words(&self.path, words)?;
        self.config.blocked_words = words.to_vec();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(words: &[BlockedWord]) -> Vec<(&str, bool)> {
        words
            .iter()
            .map(|word| (word.text.as_str(), word.exact))
            .collect()
    }

    #[test]
    fn blocked_inline_add_rename_delete_and_undo_work() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-blocked-table-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::load(dir.join("config.toml"));

        settings.start_blocked_edit(None);
        settings
            .fields
            .insert(FieldId::BlockedWord, TextEdit::new("优惠券"));
        settings.commit_blocked_inline();
        assert!(settings.blocked_edit.is_none());
        assert_eq!(texts(&settings.config.blocked_words), [("优惠券", true)]);

        // 改匹配方式并撤销
        settings.set_blocked_exact(0, false);
        assert_eq!(texts(&settings.config.blocked_words), [("优惠券", false)]);
        settings.undo_blocked();
        assert_eq!(texts(&settings.config.blocked_words), [("优惠券", true)]);
        settings.set_blocked_exact(0, false);

        // 重复词报错并保持编辑态
        settings.start_blocked_edit(None);
        settings
            .fields
            .insert(FieldId::BlockedWord, TextEdit::new("优惠券"));
        settings.commit_blocked_inline();
        assert!(
            settings
                .blocked_edit
                .as_ref()
                .and_then(|e| e.error.as_ref())
                .is_some()
        );
        settings.cancel_blocked_inline();

        // 删除并撤销
        settings.delete_blocked(&[0]);
        assert!(settings.config.blocked_words.is_empty());
        assert!(settings.blocked_undo.offered());
        settings.undo_blocked();
        assert_eq!(texts(&settings.config.blocked_words), [("优惠券", false)]);

        let _ = std::fs::remove_dir_all(dir);
    }

    /// 页面开着时候选右键加了一个屏蔽词：之后新增、改名都不冲掉它。
    #[test]
    fn inline_edits_keep_words_blocked_outside_the_page() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-blocked-outside-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::load(dir.join("config.toml"));
        let ad = BlockedWord::containing("广告").unwrap();
        settings.write_blocked(&[ad]).unwrap();
        settings.refresh_blocked();
        let block = |settings: &Settings, index: usize, text: &str| {
            let mut words = load_blocked_words(&settings.path);
            words.insert(index, BlockedWord::exact(text).unwrap());
            Config::set_blocked_words(&settings.path, &words).unwrap();
        };

        settings.start_blocked_edit(None);
        settings
            .fields
            .insert(FieldId::BlockedWord, TextEdit::new("优惠券"));
        block(&settings, 1, "右键加的");
        settings.commit_blocked_inline();
        assert_eq!(
            texts(&load_blocked_words(&settings.path)),
            [("优惠券", true), ("广告", false), ("右键加的", true)]
        );

        settings.start_blocked_edit(Some(1));
        settings
            .fields
            .insert(FieldId::BlockedWord, TextEdit::new("推广"));
        block(&settings, 0, "又一个");
        settings.commit_blocked_inline();
        assert_eq!(
            texts(&load_blocked_words(&settings.path)),
            [
                ("又一个", true),
                ("优惠券", true),
                ("推广", false),
                ("右键加的", true)
            ]
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
