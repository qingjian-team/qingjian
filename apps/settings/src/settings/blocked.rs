//! 屏蔽词页的数据管理：行内新增/编辑、搜索、50 步增量撤销、与 `.tsv` / `.txt` 导入导出。
//! 数据仍存在 `config.toml` 的 `[dictionaries] blocked`。

use std::collections::HashSet;

use bamboo_slip::{TableEvent, TextEdit};
use qingjian_platform::Config;

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Popup};
use crate::stats::group_digits;
use crate::system::file_stamp::file_stamp;

/// 屏蔽词 TSV 导出文件的首行标识。
const BLOCKED_HEADER: &str = "# qingjian-blocked-v1";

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
    RestoreDeleted(Vec<(usize, String)>),

    RemoveInserted(Vec<usize>),

    Rename { index: usize, previous: String },
}

impl Settings {
    /// 按搜索词筛选屏蔽词，返回 `config.dictionaries.blocked` 下标；完全匹配排最前。
    pub fn matching_blocked_indices(&self) -> Vec<usize> {
        let query = self
            .fields
            .get(&FieldId::BlockedSearch)
            .map(|edit| edit.text().trim())
            .unwrap_or_default();
        if query.is_empty() {
            return (0..self.config.dictionaries.blocked.len()).collect();
        }
        let needle = query.to_lowercase();
        let mut exact = Vec::new();
        let mut contains = Vec::new();
        for (index, word) in self.config.dictionaries.blocked.iter().enumerate() {
            let lower = word.to_lowercase();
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
                let Some(word) = self.config.dictionaries.blocked.get(real).cloned() else {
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
                    word,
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
        let word = self
            .fields
            .get(&FieldId::BlockedWord)
            .map(|field| field.text().trim().to_owned())
            .unwrap_or_default();
        if word.is_empty() {
            self.cancel_blocked_inline();
            return;
        }
        // 整份写回之前先跟上配置（候选右键可能刚加过一个），正在改的那个按词找回现在的下标
        let editing = edit
            .index
            .and_then(|index| self.config.dictionaries.blocked.get(index).cloned());
        self.refresh_blocked();
        let blocked = &self.config.dictionaries.blocked;
        let index = editing.and_then(|old| blocked.iter().position(|word| *word == old));
        if edit.index.is_some() && index.is_none() {
            self.cancel_blocked_inline();
            return;
        }
        let duplicate = self
            .config
            .dictionaries
            .blocked
            .iter()
            .enumerate()
            .any(|(i, existing)| index != Some(i) && existing == &word);
        if duplicate {
            self.refuse_blocked_inline(tr_args("blocked.duplicate", &[("word", &word)]));
            return;
        }
        let mut words = self.config.dictionaries.blocked.clone();
        let undo = match index {
            Some(index) => {
                if words.get(index).is_some_and(|old| old == &word) {
                    self.cancel_blocked_inline();
                    return;
                }
                let previous = words[index].clone();
                words[index] = word;
                BlockedUndo::Rename { index, previous }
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
            .filter(|&i| i < self.config.dictionaries.blocked.len())
            .collect();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.is_empty() {
            return;
        }
        let removed: Vec<(usize, String)> = sorted
            .iter()
            .map(|&index| (index, self.config.dictionaries.blocked[index].clone()))
            .collect();
        // 写盘前重读配置，保留设置窗口开着时候选右键刚加入的新屏蔽词
        self.refresh_blocked();
        let mut words = self.config.dictionaries.blocked.clone();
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
            tr_args("common.deleted_one", &[("name", &removed[0].1)])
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
        if let Ok(disk) = Config::load(&self.path)
            && disk.dictionaries.blocked != self.config.dictionaries.blocked
        {
            self.set_loaded_blocked(disk.dictionaries.blocked);
            self.blocked_undo.clear();
            self.blocked_undo
                .set_notice(tr("phrases.changed_elsewhere"));
            return;
        }
        let Some(patch) = self.blocked_undo.pop(tr("table.undone")) else {
            return;
        };
        let mut words = self.config.dictionaries.blocked.clone();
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
            BlockedUndo::Rename { index, previous } => {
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
        let incoming = parse_blocked_file(&text);
        self.refresh_blocked();
        let mut words = self.config.dictionaries.blocked.clone();
        let before_len = words.len();
        let mut existing = 0usize;
        let known: HashSet<String> = words.iter().cloned().collect();
        for word in incoming {
            if known.contains(&word) {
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
        let words = &self.config.dictionaries.blocked;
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
        let content = format_blocked_tsv(words);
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

    /// 配置文件变过就重读屏蔽词：设置窗口开着时，候选右键可能刚加过一个。
    pub(super) fn refresh_blocked(&mut self) {
        // 先取戳再读：读的途中又变了的，下次对不上会再读
        let stamp = file_stamp(&self.path);
        if stamp == self.blocked_stamp {
            return;
        }
        self.blocked_stamp = stamp;
        if let Ok(disk) = Config::load(&self.path)
            && disk.dictionaries.blocked != self.config.dictionaries.blocked
        {
            self.set_loaded_blocked(disk.dictionaries.blocked);
        }
    }

    /// 换成配置里读来的；撤销记录按下标记，列表换了就对不上，一并作废。
    fn set_loaded_blocked(&mut self, loaded: Vec<String>) {
        self.blocked_undo.clear();
        self.config.dictionaries.blocked = loaded;
        self.blocked_ids = (0..self.config.dictionaries.blocked.len())
            .map(|_| self.alloc_row_id())
            .collect();
        self.blocked_table.clear();
    }

    fn write_blocked(&mut self, words: &[String]) -> Result<(), String> {
        Config::set_array(&self.path, "dictionaries", "blocked", words)
            .map_err(|error| error.to_string())?;
        self.config.dictionaries.blocked = words.to_vec();
        Ok(())
    }
}

/// 解析屏蔽词 `.tsv` / `.txt`：跳过空行与 `#` 注释/文件标识行，去重保序。
pub fn parse_blocked_file(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let trimmed = line.trim().trim_start_matches('\u{feff}');
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let word = trimmed.split('\t').next().unwrap_or(trimmed).trim();
        if !word.is_empty() && seen.insert(word) {
            out.push(word.to_owned());
        }
    }
    out
}

/// 序列化屏蔽词为单列 UTF-8 TSV（首行写文件标识）。
pub fn format_blocked_tsv(words: &[String]) -> String {
    let mut out = String::from(BLOCKED_HEADER);
    out.push('\n');
    for word in words {
        out.push_str(word);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_tsv_round_trips_and_accepts_plain_txt() {
        let tsv = format_blocked_tsv(&["优惠券".to_owned(), "广告".to_owned()]);
        assert!(tsv.starts_with("# qingjian-blocked-v1\n"));
        assert_eq!(parse_blocked_file(&tsv), ["优惠券", "广告"]);
        assert_eq!(
            parse_blocked_file("\u{feff}优惠券\n\n广告\n优惠券\n# 注释\n"),
            ["优惠券", "广告"]
        );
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
        assert_eq!(settings.config.dictionaries.blocked, ["优惠券"]);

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
        assert!(settings.config.dictionaries.blocked.is_empty());
        assert!(settings.blocked_undo.offered());
        settings.undo_blocked();
        assert_eq!(settings.config.dictionaries.blocked, ["优惠券"]);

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
        settings.write_blocked(&["广告".to_owned()]).unwrap();
        settings.refresh_blocked();
        let block = |settings: &Settings, words: &[&str]| {
            let words: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
            Config::set_array(&settings.path, "dictionaries", "blocked", &words).unwrap();
        };
        let on_disk =
            |settings: &Settings| Config::load(&settings.path).unwrap().dictionaries.blocked;

        settings.start_blocked_edit(None);
        settings
            .fields
            .insert(FieldId::BlockedWord, TextEdit::new("优惠券"));
        block(&settings, &["广告", "右键加的"]);
        settings.commit_blocked_inline();
        assert_eq!(on_disk(&settings), ["优惠券", "广告", "右键加的"]);

        settings.start_blocked_edit(Some(1));
        settings
            .fields
            .insert(FieldId::BlockedWord, TextEdit::new("推广"));
        block(&settings, &["又一个", "优惠券", "广告", "右键加的"]);
        settings.commit_blocked_inline();
        assert_eq!(on_disk(&settings), ["又一个", "优惠券", "推广", "右键加的"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
