//! 中文释义表的数据管理：表格内原地新增/编辑、统一搜索、50 步增量撤销与 TSV 导入导出。
//! 表里没有先后，存盘按词排序；当次会话中新增的条目放最前，重开后按词排序。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use bamboo_slip::{TableEvent, TextEdit};
use qingjian_core::ChineseGlossary;
use qingjian_platform::{load_chinese_glossary, save_chinese_glossary};

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Popup};
use crate::stats::group_digits;

/// 中文释义表格的两列。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlossColumn {
    Word,

    Text,
}

/// 正在行内新增或编辑的一条中文释义（`index: None` 为插在最上面的临时空行，`id` 为 0）。
#[derive(Debug, Clone)]
pub struct GlossInlineEdit {
    pub index: Option<usize>,

    pub id: u64,

    pub error: Option<String>,

    /// 光标该在哪一格；`focus_epoch` 每开始编辑、每没存成一次都换一个没用过的数，变了就再放过去。
    pub focus: GlossColumn,

    pub focus_epoch: u64,
}

/// 中文释义表格的一步增量撤销记录。
#[derive(Debug, Clone)]
pub enum GlossUndo {
    RestoreDeleted(Vec<(usize, String, String)>),

    Replace {
        current_word: String,
        previous_word: Option<String>,
        previous_text: Option<String>,
        replaced_existing: Option<(String, String)>,
    },

    RevertImport {
        added: Vec<String>,
        overwritten: Vec<(String, String)>,
    },
}

impl Settings {
    /// 重读 `chinese-gloss.tsv` 到内存缓存并同步条数与稳定行 id。
    pub(super) fn reload_chinese_gloss(&mut self) {
        let glossary = load_chinese_glossary(&self.path);
        let sorted = glossary.sorted_entries();
        if sorted != self.chinese_gloss_entries {
            self.chinese_gloss_entries = sorted;
            self.gloss_ids = (0..self.chinese_gloss_entries.len())
                .map(|_| self.alloc_row_id())
                .collect();
            self.gloss_table.clear();
        }
        self.chinese_gloss_count = self.chinese_gloss_entries.len();
    }

    /// 按搜索词筛选中文释义，返回 `chinese_gloss_entries` 下标：词条完全命中排最前，其次前缀，再其次包含。
    pub fn matching_gloss_indices(&self) -> Vec<usize> {
        let query = self
            .fields
            .get(&FieldId::GlossSearch)
            .map(|edit| edit.text().trim())
            .unwrap_or_default();
        if query.is_empty() {
            return (0..self.chinese_gloss_entries.len()).collect();
        }
        let needle = query.to_lowercase();
        let mut exact = Vec::new();
        let mut prefix = Vec::new();
        let mut contains = Vec::new();
        for (index, (word, gloss)) in self.chinese_gloss_entries.iter().enumerate() {
            let word_lower = word.to_lowercase();
            if word_lower == needle {
                exact.push(index);
            } else if word_lower.starts_with(&needle) {
                prefix.push(index);
            } else if word_lower.contains(&needle) || gloss.to_lowercase().contains(&needle) {
                contains.push(index);
            }
        }
        exact.extend(prefix);
        exact.extend(contains);
        exact
    }

    pub fn matching_gloss_ids(&self, matched: &[usize]) -> Vec<u64> {
        matched
            .iter()
            .filter_map(|&index| self.gloss_ids.get(index).copied())
            .collect()
    }

    pub(super) fn handle_gloss_table(&mut self, event: TableEvent) {
        let matched = self.matching_gloss_indices();
        let ids = self.matching_gloss_ids(&matched);
        let offset = usize::from(self.gloss_edit.as_ref().is_some_and(|e| e.index.is_none()));
        let to_matched = |vis: usize| vis.checked_sub(offset);
        match event {
            TableEvent::ClickRow { index, modifiers } => {
                if let Some(m) = to_matched(index) {
                    self.gloss_table.click(&ids, m, modifiers);
                }
            }
            TableEvent::ToggleRowSelect { index, modifiers } => {
                if let Some(m) = to_matched(index) {
                    self.gloss_table.toggle_select(&ids, m, modifiers);
                }
            }
            TableEvent::ToggleSelectAll => self.gloss_table.toggle_select_all(&ids),
            TableEvent::DoubleClickRow { index, column } => {
                if let Some(m) = to_matched(index)
                    && let Some(&real) = matched.get(m)
                {
                    let focus = if column == Some(1) {
                        GlossColumn::Text
                    } else {
                        GlossColumn::Word
                    };
                    self.start_gloss_edit(Some(real), focus);
                }
            }
            TableEvent::RowAction(index) => {
                if let Some(m) = to_matched(index)
                    && let (Some(&id), Some(&real)) = (ids.get(m), matched.get(m))
                {
                    self.menu = Some(Popup::GlossRow(id, real));
                }
            }
            TableEvent::DeleteRow(index) => {
                if let Some(m) = to_matched(index)
                    && let Some(&real) = matched.get(m)
                {
                    self.delete_glosses(&[real]);
                }
            }
            TableEvent::KeyStep { delta, shift } => self.gloss_table.step(&ids, delta, shift),
            TableEvent::SelectAll => self.gloss_table.select_all(&ids),
            TableEvent::ClearSelection => self.gloss_table.clear(),
            TableEvent::OpenSelected => {
                let picked = self.gloss_table.selected_indices(&ids);
                if picked.len() == 1
                    && let Some(&real) = matched.get(picked[0])
                {
                    self.start_gloss_edit(Some(real), GlossColumn::Word);
                }
            }
            TableEvent::DeleteSelected => {
                let real: Vec<usize> = self
                    .gloss_table
                    .selected_indices(&ids)
                    .into_iter()
                    .filter_map(|vis| matched.get(vis).copied())
                    .collect();
                self.request_delete_glosses(real);
            }
            TableEvent::Undo => self.undo_glosses(),
            TableEvent::ToggleRowEnabled(_) | TableEvent::BatchEnable(_) => {}
        }
    }

    pub(super) fn start_gloss_edit(&mut self, index: Option<usize>, focus: GlossColumn) {
        self.menu = None;
        // 双击正在编辑的那一行（输入框旁边的空白）不重来，已经打的字还在
        if index.is_some() && self.gloss_edit.as_ref().map(|edit| edit.index) == Some(index) {
            return;
        }
        let focus_epoch = self.alloc_row_id();
        let (edit, init_word, init_text) = match index {
            Some(real) => {
                let Some((word, text)) = self.chinese_gloss_entries.get(real).cloned() else {
                    return;
                };
                let id = self.gloss_ids.get(real).copied().unwrap_or(0);
                (
                    GlossInlineEdit {
                        index: Some(real),
                        id,
                        error: None,
                        focus,
                        focus_epoch,
                    },
                    word,
                    text,
                )
            }
            None => {
                self.fields
                    .insert(FieldId::GlossSearch, TextEdit::new(String::new()));
                self.gloss_table.clear();
                self.gloss_table.scroll_to(0);
                (
                    GlossInlineEdit {
                        index: None,
                        id: 0,
                        error: None,
                        focus,
                        focus_epoch,
                    },
                    String::new(),
                    String::new(),
                )
            }
        };
        self.fields
            .insert(FieldId::GlossWord, TextEdit::new(init_word).select_all());
        self.fields
            .insert(FieldId::GlossText, TextEdit::new(init_text).select_all());
        self.gloss_edit = Some(edit);
    }

    pub(super) fn cancel_gloss_inline(&mut self) {
        self.gloss_edit = None;
        self.fields.remove(&FieldId::GlossWord);
        self.fields.remove(&FieldId::GlossText);
    }

    /// 焦点离开正在编辑的那一行：填全了就存，没填全就放弃。
    pub(super) fn leave_gloss_inline(&mut self) {
        let filled = |id| {
            self.fields
                .get(&id)
                .is_some_and(|edit| !edit.text().trim().is_empty())
        };
        if filled(FieldId::GlossWord) && filled(FieldId::GlossText) {
            self.commit_gloss_inline();
        } else {
            self.cancel_gloss_inline();
        }
    }

    /// 这一行存不了：留在编辑状态、显示原因，光标放到 `column`（不给就回到原来那格）。
    fn refuse_gloss_inline(&mut self, error: String, column: Option<GlossColumn>) {
        let epoch = self.alloc_row_id();
        if let Some(active) = self.gloss_edit.as_mut() {
            active.error = Some(error);
            active.focus = column.unwrap_or(active.focus);
            active.focus_epoch = epoch;
        }
    }

    /// 保存行内正在编辑的一条中文释义：缺词或缺释义时留在行内提示，未改动则直接退出。
    pub(super) fn commit_gloss_inline(&mut self) {
        let Some(edit) = self.gloss_edit.clone() else {
            return;
        };
        let word = self
            .fields
            .get(&FieldId::GlossWord)
            .map(|e| e.text().trim().to_owned())
            .unwrap_or_default();
        let text = self
            .fields
            .get(&FieldId::GlossText)
            .map(|e| e.text().trim().to_owned())
            .unwrap_or_default();
        if word.is_empty() {
            self.refuse_gloss_inline(tr("gloss.need_word").to_owned(), Some(GlossColumn::Word));
            return;
        }
        if text.is_empty() {
            self.refuse_gloss_inline(tr("gloss.need_text").to_owned(), Some(GlossColumn::Text));
            return;
        }

        let mut glossary = self.glossary_from_entries();
        let mut entries = self.chinese_gloss_entries.clone();
        let mut ids = self.gloss_ids.clone();

        let (undo, notice) = match edit.index {
            Some(real) => {
                let Some((old_word, old_text)) = entries.get(real).cloned() else {
                    self.cancel_gloss_inline();
                    return;
                };
                if old_word == word && old_text == text {
                    self.cancel_gloss_inline();
                    return;
                }
                let mut replaced_existing = None;
                let mut notice = None;
                if old_word != word {
                    glossary.remove(&old_word);
                    if let Some(dup_pos) = entries.iter().position(|(w, _)| w == &word) {
                        let (_, dup_text) = entries.remove(dup_pos);
                        if dup_pos < ids.len() {
                            ids.remove(dup_pos);
                        }
                        replaced_existing = Some((word.clone(), dup_text));
                        notice = Some(tr_args("gloss.replaced", &[("word", &word)]));
                        let adj = if dup_pos < real { real - 1 } else { real };
                        entries[adj] = (word.clone(), text.clone());
                    } else {
                        entries[real] = (word.clone(), text.clone());
                    }
                } else {
                    entries[real].1 = text.clone();
                }
                glossary.insert(word.clone(), text);
                (
                    GlossUndo::Replace {
                        current_word: word,
                        previous_word: Some(old_word),
                        previous_text: Some(old_text),
                        replaced_existing,
                    },
                    notice,
                )
            }
            None => {
                let mut replaced_existing = None;
                let mut notice = None;
                if let Some(dup_pos) = entries.iter().position(|(w, _)| w == &word) {
                    let (_, dup_text) = entries.remove(dup_pos);
                    if dup_pos < ids.len() {
                        ids.remove(dup_pos);
                    }
                    replaced_existing = Some((word.clone(), dup_text));
                    notice = Some(tr_args("gloss.replaced", &[("word", &word)]));
                }
                entries.insert(0, (word.clone(), text.clone()));
                let id = self.alloc_row_id();
                ids.insert(0, id);
                glossary.insert(word.clone(), text);
                (
                    GlossUndo::Replace {
                        current_word: word,
                        previous_word: None,
                        previous_text: None,
                        replaced_existing,
                    },
                    notice,
                )
            }
        };

        if let Err(error) = save_chinese_glossary(&self.path, &glossary) {
            self.refuse_gloss_inline(error, None);
            return;
        }
        self.chinese_gloss_entries = entries;
        self.gloss_ids = ids;
        self.chinese_gloss_count = self.chinese_gloss_entries.len();
        self.gloss_undo.push(undo, notice);
        self.cancel_gloss_inline();
    }

    pub(super) fn request_delete_glosses(&mut self, indices: Vec<usize>) {
        if indices.is_empty() {
            return;
        }
        if indices.len() == 1 {
            self.delete_glosses(&indices);
        } else {
            self.gloss_delete_confirm = Some(indices);
        }
    }

    pub(super) fn confirm_delete_glosses(&mut self) {
        if let Some(indices) = self.gloss_delete_confirm.take() {
            self.delete_glosses(&indices);
        }
    }

    pub(super) fn delete_glosses(&mut self, indices: &[usize]) {
        let mut sorted: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&i| i < self.chinese_gloss_entries.len())
            .collect();
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.is_empty() {
            return;
        }
        let mut entries = self.chinese_gloss_entries.clone();
        let mut removed = Vec::with_capacity(sorted.len());
        for &index in &sorted {
            let (word, text) = entries[index].clone();
            removed.push((index, word, text));
        }
        for &index in sorted.iter().rev() {
            entries.remove(index);
        }
        let glossary = glossary_of(&entries);
        if let Err(error) = save_chinese_glossary(&self.path, &glossary) {
            self.gloss_undo.set_notice(error);
            return;
        }
        self.chinese_gloss_entries = entries;
        for &index in sorted.iter().rev() {
            if index < self.gloss_ids.len() {
                self.gloss_ids.remove(index);
            }
        }
        self.chinese_gloss_count = self.chinese_gloss_entries.len();
        self.gloss_table.clear();
        let notice = if removed.len() == 1 {
            tr_args("common.deleted_one", &[("name", &removed[0].1)])
        } else {
            tr_args(
                "common.deleted",
                &[("n", &group_digits(removed.len() as u64))],
            )
        };
        self.gloss_undo
            .push(GlossUndo::RestoreDeleted(removed), Some(notice));
    }

    pub(super) fn undo_glosses(&mut self) {
        if !self.gloss_undo.can_undo() {
            return;
        }
        let disk = load_chinese_glossary(&self.path).sorted_entries();
        let mut current_sorted = self.chinese_gloss_entries.clone();
        current_sorted.sort_by(|a, b| a.0.cmp(&b.0));
        if disk != current_sorted {
            self.reload_chinese_gloss();
            self.gloss_undo.clear();
            self.gloss_undo.set_notice(tr("phrases.changed_elsewhere"));
            return;
        }
        let Some(patch) = self.gloss_undo.pop(tr("table.undone")) else {
            return;
        };
        let mut entries = self.chinese_gloss_entries.clone();
        let mut ids = self.gloss_ids.clone();
        match patch {
            GlossUndo::RestoreDeleted(mut items) => {
                items.sort_by_key(|(index, _, _)| *index);
                for (index, word, text) in items {
                    let pos = index.min(entries.len());
                    entries.insert(pos, (word, text));
                    let id = self.alloc_row_id();
                    ids.insert(pos.min(ids.len()), id);
                }
            }
            GlossUndo::Replace {
                current_word,
                previous_word,
                previous_text,
                replaced_existing,
            } => {
                if let Some(pos) = entries.iter().position(|(w, _)| w == &current_word) {
                    if let (Some(prev_word), Some(prev_text)) = (previous_word, previous_text) {
                        entries[pos] = (prev_word, prev_text);
                    } else {
                        entries.remove(pos);
                        if pos < ids.len() {
                            ids.remove(pos);
                        }
                    }
                }
                if let Some((word, text)) = replaced_existing {
                    entries.push((word, text));
                    let id = self.alloc_row_id();
                    ids.push(id);
                }
            }
            GlossUndo::RevertImport { added, overwritten } => {
                let added: HashSet<String> = added.into_iter().collect();
                let mut overwritten: HashMap<String, String> = overwritten.into_iter().collect();
                (entries, ids) = entries
                    .into_iter()
                    .zip(ids)
                    .filter(|((word, _), _)| !added.contains(word))
                    .unzip();
                for (word, text) in &mut entries {
                    if let Some(before) = overwritten.remove(word) {
                        *text = before;
                    }
                }
            }
        }
        let glossary = glossary_of(&entries);
        if let Err(error) = save_chinese_glossary(&self.path, &glossary) {
            self.gloss_undo.set_notice(error);
            return;
        }
        self.chinese_gloss_entries = entries;
        self.gloss_ids = ids;
        self.chinese_gloss_count = self.chinese_gloss_entries.len();
        self.gloss_table.clear();
    }

    /// 选一份中文词条释义表（UTF-8 TSV，`词条<Tab>释义`）导入。
    pub(super) fn import_chinese_gloss(&mut self) {
        let Some(source) = self
            .file_dialog()
            .set_title(tr("candidates.chinese_gloss_import_title"))
            .add_filter(tr("candidates.chinese_gloss_filter"), &["tsv", "txt"])
            .add_filter(tr("import.all_files"), &["*"])
            .pick_file()
        else {
            return;
        };
        self.import_chinese_gloss_from_path(&source);
    }

    /// 与现有表合并保存，同词的换成导入的，支持撤销。
    fn import_chinese_gloss_from_path(&mut self, source: &Path) {
        let text = match std::fs::read_to_string(source) {
            Ok(text) => text,
            Err(error) => {
                self.gloss_undo
                    .set_notice(tr_args("phrases.cant_read", &[("error", &error)]));
                return;
            }
        };
        let (incoming, skipped) = ChineseGlossary::parse_tsv(&text);
        if incoming.is_empty() {
            self.gloss_undo.set_notice(tr("gloss.import_empty"));
            return;
        }
        self.reload_chinese_gloss();
        let mut entries = self.chinese_gloss_entries.clone();
        let positions: HashMap<String, usize> = entries
            .iter()
            .enumerate()
            .map(|(index, (word, _))| (word.clone(), index))
            .collect();
        let mut fresh = Vec::new();
        let mut overwritten = Vec::new();
        for (word, gloss) in incoming.sorted_entries() {
            match positions.get(&word) {
                Some(&index) => {
                    let existing = &mut entries[index].1;
                    if *existing != gloss {
                        overwritten.push((word, std::mem::replace(existing, gloss)));
                    }
                }
                None => fresh.push((word, gloss)),
            }
        }
        let added: Vec<String> = fresh.iter().map(|(word, _)| word.clone()).collect();
        // 新增的放最前
        let mut ids: Vec<u64> = fresh.iter().map(|_| self.alloc_row_id()).collect();
        ids.extend(&self.gloss_ids);
        fresh.append(&mut entries);
        let entries = fresh;
        if added.is_empty() && overwritten.is_empty() {
            let msg = tr_args("gloss.imported", &[("n", &"0")]);
            self.gloss_undo.set_notice(msg);
            return;
        }
        let glossary = glossary_of(&entries);
        if let Err(error) = save_chinese_glossary(&self.path, &glossary) {
            self.gloss_undo.set_notice(error);
            return;
        }
        self.chinese_gloss_entries = entries;
        self.gloss_ids = ids;
        self.chinese_gloss_count = self.chinese_gloss_entries.len();
        let mut notice = if !overwritten.is_empty() {
            tr_args(
                "gloss.imported_updated",
                &[
                    ("n", &group_digits(added.len() as u64)),
                    ("updated", &group_digits(overwritten.len() as u64)),
                ],
            )
        } else {
            tr_args(
                "gloss.imported",
                &[("n", &group_digits(added.len() as u64))],
            )
        };
        if skipped > 0 {
            notice.push_str(&tr_args(
                "candidates.chinese_gloss_skipped",
                &[("n", &group_digits(skipped as u64))],
            ));
        }
        self.gloss_undo
            .push(GlossUndo::RevertImport { added, overwritten }, Some(notice));
    }

    /// 导出全部中文词条释义为 UTF-8 TSV。
    pub(super) fn export_chinese_gloss(&mut self) {
        let glossary = self.glossary_from_entries();
        if glossary.is_empty() {
            self.gloss_undo.set_notice(tr("gloss.nothing_to_export"));
            return;
        }
        let date = jiff::ZonedDateTime::now().date();
        let name = tr_args("candidates.chinese_gloss_export_name", &[("date", &date)]);
        let Some(target) = self
            .file_dialog()
            .set_title(tr("candidates.chinese_gloss_export_title"))
            .set_file_name(name)
            .add_filter(tr("candidates.chinese_gloss_filter"), &["tsv", "txt"])
            .save_file()
        else {
            return;
        };
        let notice = match std::fs::write(&target, glossary.to_tsv()) {
            Ok(()) => tr_args(
                "phrases.exported",
                &[
                    ("n", &group_digits(glossary.len() as u64)),
                    ("path", &target.display()),
                ],
            ),
            Err(error) => tr_args("phrases.cant_write", &[("error", &error)]),
        };
        self.gloss_undo.set_notice(notice);
    }

    fn glossary_from_entries(&self) -> ChineseGlossary {
        glossary_of(&self.chinese_gloss_entries)
    }
}

fn glossary_of(entries: &[(String, String)]) -> ChineseGlossary {
    let mut glossary = ChineseGlossary::new();
    for (word, gloss) in entries {
        glossary.insert(word.clone(), gloss.clone());
    }
    glossary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_edit_rename_search_delete_and_undo_chinese_gloss() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-chinese-gloss-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::load(dir.join("config.toml"));
        settings.open_page(crate::page_id::PageId::ChineseGloss);
        assert_eq!(settings.chinese_gloss_count, 0);

        // 新增两条（新增置顶）
        settings.start_gloss_edit(None, GlossColumn::Word);
        settings
            .fields
            .insert(FieldId::GlossWord, TextEdit::new("恰纳加菜"));
        settings.fields.insert(
            FieldId::GlossText,
            TextEdit::new("土耳其的一个地方，特洛伊遗址所在地"),
        );
        settings.commit_gloss_inline();
        assert!(settings.gloss_edit.is_none());
        assert_eq!(settings.chinese_gloss_count, 1);

        settings.start_gloss_edit(None, GlossColumn::Word);
        settings
            .fields
            .insert(FieldId::GlossWord, TextEdit::new("恰纳"));
        settings
            .fields
            .insert(FieldId::GlossText, TextEdit::new("简称"));
        settings.commit_gloss_inline();
        assert_eq!(settings.chinese_gloss_count, 2);
        assert_eq!(settings.chinese_gloss_entries[0].0, "恰纳");

        // 搜索精准优先：搜「恰纳」时完全匹配排第 1，前缀匹配排第 2
        settings
            .fields
            .insert(FieldId::GlossSearch, TextEdit::new("恰纳"));
        let hits = settings.matching_gloss_indices();
        assert_eq!(hits.len(), 2);
        assert_eq!(settings.chinese_gloss_entries[hits[0]].0, "恰纳");
        assert_eq!(settings.chinese_gloss_entries[hits[1]].0, "恰纳加菜");

        // 行内编辑改名：把第 0 条「恰纳」改成「青简」
        settings.start_gloss_edit(Some(0), GlossColumn::Word);
        settings
            .fields
            .insert(FieldId::GlossWord, TextEdit::new("青简"));
        settings
            .fields
            .insert(FieldId::GlossText, TextEdit::new("开源输入法"));
        settings.commit_gloss_inline();
        let reloaded = load_chinese_glossary(&settings.path);
        assert_eq!(reloaded.get("恰纳"), None);
        assert_eq!(reloaded.get("青简"), Some("开源输入法"));

        // 删除一条并撤销
        settings.delete_glosses(&[0]);
        assert_eq!(settings.chinese_gloss_count, 1);
        settings.undo_glosses();
        assert_eq!(settings.chinese_gloss_count, 2);
        assert_eq!(
            load_chinese_glossary(&settings.path).get("青简"),
            Some("开源输入法")
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    /// 几万条的表导入与撤销按词查找，不逐条扫整表；同词的换成导入的，撤销后回到原样。
    #[test]
    fn importing_a_large_table_merges_and_undoes() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-gloss-import-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::load(dir.join("config.toml"));
        let table = |range: std::ops::Range<usize>, gloss: &str| -> String {
            range.map(|n| format!("词{n}\t{gloss}\n")).collect()
        };
        let source = dir.join("import.tsv");
        std::fs::write(&source, table(0..30_000, "旧")).unwrap();
        settings.import_chinese_gloss_from_path(&source);
        assert_eq!(settings.chinese_gloss_count, 30_000);

        let started = std::time::Instant::now();
        std::fs::write(&source, table(20_000..60_000, "新")).unwrap();
        settings.import_chinese_gloss_from_path(&source);
        assert_eq!(settings.chinese_gloss_count, 60_000);
        assert_eq!(settings.gloss_ids.len(), 60_000);
        let glossary = load_chinese_glossary(&settings.path);
        assert_eq!(glossary.get("词25000"), Some("新"));
        assert_eq!(glossary.get("词1"), Some("旧"));

        settings.undo_glosses();
        println!("import + undo: {:?}", started.elapsed());
        assert_eq!(settings.chinese_gloss_count, 30_000);
        assert_eq!(settings.gloss_ids.len(), 30_000);
        let glossary = load_chinese_glossary(&settings.path);
        assert_eq!(glossary.get("词25000"), Some("旧"));
        assert_eq!(glossary.get("词50000"), None);

        let _ = std::fs::remove_dir_all(dir);
    }
}
