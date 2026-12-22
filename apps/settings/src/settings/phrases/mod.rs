//! 自定义短语的数据管理：虚拟表格交互、统一搜索、增量 50 步撤销、弹窗编辑与 TSV/TOML 导入导出。

#[cfg(test)]
mod tests;

use bamboo_slip::{TableEvent, TextEdit};
use qingjian_core::CustomPhrase;
use qingjian_core::custom_phrase::{
    DEFAULT_WEIGHT, MAX_PHRASES, WEIGHTS, merge_imported, parse_weight, validate_phrases,
};
use qingjian_platform::{
    Config, export_phrases, export_phrases_tsv, import_phrases, load_phrases, phrases_path,
};

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, Popup};
use crate::phrase_editor::PhraseEditor;
use crate::stats::group_digits;
use crate::system::file_stamp::file_stamp;

/// 短语表格的一步增量撤销记录（不整表拷贝，十万条仍低内存）。
#[derive(Debug, Clone)]
pub enum PhraseUndo {
    /// 撤销删除：按原下标升序把删掉的短语插回。
    RestoreDeleted(Vec<(usize, CustomPhrase)>),

    /// 撤销新增或导入：把新增的那几条删掉（保存其下标）。
    RemoveInserted(Vec<usize>),

    /// 撤销单条编辑：把第 `index` 条改回 `previous`。
    Replace {
        index: usize,
        previous: CustomPhrase,
    },

    /// 撤销启用/停用（单条或批量）：记下每条原来的 `enabled`。
    SetEnabled(Vec<(usize, bool)>),
}

impl Settings {
    /// 按搜索词筛选短语，返回原列表下标：输入码完全匹配排最前，其次前缀匹配，再其次编码/内容/备注包含。
    pub fn matching_phrase_indices(&self) -> Vec<usize> {
        let query = self
            .fields
            .get(&FieldId::PhraseSearch)
            .map(|edit| edit.text().trim())
            .unwrap_or_default();
        if query.is_empty() {
            return (0..self.config.custom_phrases.len()).collect();
        }
        let needle = query.to_lowercase();
        let mut exact = Vec::new();
        let mut prefix = Vec::new();
        let mut contains = Vec::new();
        for (index, phrase) in self.config.custom_phrases.iter().enumerate() {
            let code_lower = phrase.code.to_lowercase();
            if code_lower == needle {
                exact.push(index);
            } else if code_lower.starts_with(&needle) {
                prefix.push(index);
            } else if code_lower.contains(&needle)
                || phrase.text.to_lowercase().contains(&needle)
                || phrase
                    .comment
                    .as_deref()
                    .is_some_and(|c| c.to_lowercase().contains(&needle))
            {
                contains.push(index);
            }
        }
        exact.extend(prefix);
        exact.extend(contains);
        exact
    }

    /// 筛选后各行对应的稳定 id，供表格选区与渲染共用。
    pub fn matching_phrase_ids(&self, matched: &[usize]) -> Vec<u64> {
        matched
            .iter()
            .filter_map(|&index| self.phrase_ids.get(index).copied())
            .collect()
    }

    /// 短语弹窗中是否存在「同输入码且同有效候选位置」的竞争条目（存在时才显示权重步进框）。
    pub fn phrase_has_rivals(&self, editor: &PhraseEditor) -> bool {
        let code = self
            .fields
            .get(&FieldId::PhraseCode)
            .map(|edit| edit.text().trim())
            .unwrap_or_default();
        if code.is_empty() {
            return false;
        }
        let target_pos = editor.position.unwrap_or(1);
        self.config
            .custom_phrases
            .iter()
            .enumerate()
            .any(|(index, item)| {
                editor.index != Some(index)
                    && item.code == code
                    && item.position.unwrap_or(1) == target_pos
            })
    }

    pub(super) fn handle_phrase_table(&mut self, event: TableEvent) {
        let matched = self.matching_phrase_indices();
        let ids = self.matching_phrase_ids(&matched);
        match event {
            TableEvent::ClickRow { index, modifiers } => {
                self.phrase_table.click(&ids, index, modifiers);
            }
            TableEvent::ToggleRowSelect { index, modifiers } => {
                self.phrase_table.toggle_select(&ids, index, modifiers);
            }
            TableEvent::ToggleSelectAll => {
                self.phrase_table.toggle_select_all(&ids);
            }
            TableEvent::DoubleClickRow { index, .. } => {
                if let Some(&real) = matched.get(index) {
                    self.open_phrase(Some(real));
                }
            }
            TableEvent::ToggleRowEnabled(index) => {
                if let Some(&real) = matched.get(index) {
                    let next = self
                        .config
                        .custom_phrases
                        .get(real)
                        .is_some_and(|p| !p.enabled);
                    self.set_phrases_enabled(&[real], next);
                }
            }
            TableEvent::RowAction(index) => {
                if let (Some(&id), Some(&real)) = (ids.get(index), matched.get(index)) {
                    self.menu = Some(Popup::PhraseRow(id, real));
                }
            }
            TableEvent::DeleteRow(index) => {
                if let Some(&real) = matched.get(index) {
                    self.delete_phrases(&[real]);
                }
            }
            TableEvent::KeyStep { delta, shift } => {
                self.phrase_table.step(&ids, delta, shift);
            }
            TableEvent::SelectAll => self.phrase_table.select_all(&ids),
            TableEvent::ClearSelection => self.phrase_table.clear(),
            TableEvent::OpenSelected => {
                let picked = self.phrase_table.selected_indices(&ids);
                if picked.len() == 1
                    && let Some(&real) = matched.get(picked[0])
                {
                    self.open_phrase(Some(real));
                }
            }
            TableEvent::DeleteSelected => {
                let real: Vec<usize> = self
                    .phrase_table
                    .selected_indices(&ids)
                    .into_iter()
                    .filter_map(|vis| matched.get(vis).copied())
                    .collect();
                self.request_delete_phrases(real);
            }
            TableEvent::BatchEnable(on) => {
                let real: Vec<usize> = self
                    .phrase_table
                    .selected_indices(&ids)
                    .into_iter()
                    .filter_map(|vis| matched.get(vis).copied())
                    .collect();
                self.set_phrases_enabled(&real, on);
            }
            TableEvent::Undo => self.undo_phrases(),
        }
    }

    pub(super) fn request_delete_phrases(&mut self, indices: Vec<usize>) {
        if indices.is_empty() {
            return;
        }
        if indices.len() == 1 {
            self.delete_phrases(&indices);
        } else {
            self.phrase_delete_confirm = Some(indices);
        }
    }

    pub(super) fn confirm_delete_phrases(&mut self) {
        if let Some(indices) = self.phrase_delete_confirm.take() {
            self.delete_phrases(&indices);
        }
    }

    pub(super) fn delete_phrases(&mut self, indices: &[usize]) {
        if indices.is_empty() {
            return;
        }
        let mut sorted = self.reread_phrases(indices);
        sorted.sort_unstable();
        sorted.dedup();
        if sorted.is_empty() {
            return;
        }
        let mut list = self.config.custom_phrases.clone();
        let mut removed = Vec::with_capacity(sorted.len());
        for &index in &sorted {
            removed.push((index, list[index].clone()));
        }
        for &index in sorted.iter().rev() {
            list.remove(index);
        }
        if let Err(error) = self.write_phrases(&list) {
            self.phrase_undo.set_notice(error);
            return;
        }
        for &index in sorted.iter().rev() {
            if index < self.phrase_ids.len() {
                self.phrase_ids.remove(index);
            }
        }
        self.phrase_table.clear();
        let notice = if removed.len() == 1 {
            tr_args("common.deleted_one", &[("name", &removed[0].1.code)])
        } else {
            tr_args(
                "common.deleted",
                &[("n", &group_digits(removed.len() as u64))],
            )
        };
        self.phrase_undo
            .push(PhraseUndo::RestoreDeleted(removed), Some(notice));
    }

    pub(super) fn set_phrases_enabled(&mut self, indices: &[usize], on: bool) {
        let indices = self.reread_phrases(indices);
        let mut list = self.config.custom_phrases.clone();
        let mut changes = Vec::new();
        for index in indices {
            if let Some(phrase) = list.get_mut(index)
                && phrase.enabled != on
            {
                changes.push((index, phrase.enabled));
                phrase.enabled = on;
            }
        }
        if changes.is_empty() {
            return;
        }
        if let Err(error) = self.write_phrases(&list) {
            self.phrase_undo.set_notice(error);
            return;
        }
        let notice = if changes.len() > 1 {
            let key = if on {
                "phrases.enabled"
            } else {
                "phrases.disabled"
            };
            Some(tr_args(key, &[("n", &group_digits(changes.len() as u64))]))
        } else {
            None
        };
        self.phrase_undo
            .push(PhraseUndo::SetEnabled(changes), notice);
    }

    pub(super) fn open_phrase(&mut self, index: Option<usize>) {
        self.menu = None;
        let (editor, code, weight, comment, text) =
            match index.and_then(|i| Some((i, self.config.custom_phrases.get(i)?))) {
                Some((i, phrase)) => (
                    PhraseEditor::edit(i, phrase),
                    phrase.code.clone(),
                    phrase.weight,
                    phrase.comment.clone().unwrap_or_default(),
                    phrase.text.clone(),
                ),
                None => (
                    PhraseEditor::new(),
                    String::new(),
                    DEFAULT_WEIGHT,
                    String::new(),
                    String::new(),
                ),
            };
        self.fields.insert(FieldId::PhraseCode, TextEdit::new(code));
        self.fields
            .insert(FieldId::PhraseWeight, TextEdit::new(weight.to_string()));
        self.fields
            .insert(FieldId::PhraseComment, TextEdit::new(comment));
        self.fields
            .insert(FieldId::PhraseText, TextEdit::multiline(text));
        self.phrase = Some(editor);
    }

    pub(super) fn close_phrase(&mut self) {
        self.phrase = None;
        self.fields.remove(&FieldId::PhraseCode);
        self.fields.remove(&FieldId::PhraseWeight);
        self.fields.remove(&FieldId::PhraseComment);
        self.fields.remove(&FieldId::PhraseText);
    }

    pub(super) fn set_phrase_position(&mut self, pos: Option<usize>) {
        if let Some(editor) = self.phrase.as_mut() {
            editor.position = pos.filter(|&p| p > 1);
            editor.error = None;
        }
    }

    /// 步进调整弹窗中的权重（1–999）。
    pub(super) fn step_phrase_weight(&mut self, delta: i32) {
        let min = i64::from(*WEIGHTS.start());
        let max = i64::from(*WEIGHTS.end());
        let raw = self
            .fields
            .get(&FieldId::PhraseWeight)
            .map(|edit| edit.text().trim().to_owned())
            .unwrap_or_default();
        let base = raw.parse::<i64>().unwrap_or(i64::from(DEFAULT_WEIGHT));
        let next = (base + i64::from(delta)).clamp(min, max);
        self.fields
            .insert(FieldId::PhraseWeight, TextEdit::new(next.to_string()));
        if let Some(editor) = self.phrase.as_mut() {
            editor.error = None;
        }
    }

    /// 存卡片（`delete` 时删掉这条）：整张表校验写回，失败把原因留在卡片里。
    pub(super) fn save_phrase(&mut self, delete: bool) {
        let Some(editor) = self.phrase.clone() else {
            return;
        };
        if delete {
            if let Some(index) = editor.index {
                self.close_phrase();
                self.delete_phrases(&[index]);
            }
            return;
        }
        let phrase = match self.phrase_draft(&editor) {
            Ok(phrase) => phrase,
            Err(error) => {
                if let Some(ed) = self.phrase.as_mut() {
                    ed.error = Some(error);
                    ed.confirm_delete = false;
                }
                return;
            }
        };
        self.refresh_phrases();
        let mut list = self.config.custom_phrases.clone();
        let undo = match editor.index {
            Some(index) => {
                if list.get(index) != editor.original.as_ref() {
                    if let Some(ed) = self.phrase.as_mut() {
                        ed.error = Some(tr("phrases.changed_elsewhere").to_owned());
                        ed.confirm_delete = false;
                    }
                    return;
                }
                let previous = list[index].clone();
                list[index] = phrase;
                PhraseUndo::Replace { index, previous }
            }
            None => {
                list.insert(0, phrase);
                PhraseUndo::RemoveInserted(vec![0])
            }
        };
        match self.write_phrases(&list) {
            Ok(()) => {
                if editor.index.is_none() {
                    let id = self.alloc_row_id();
                    self.phrase_ids.insert(0, id);
                    // 新的一条在最前面：搜索词留着可能把它筛掉，滚在下面也看不见
                    self.reset_field(FieldId::PhraseSearch);
                    self.phrase_table.clear();
                    self.phrase_table.scroll_to(0);
                }
                self.phrase_undo.push(undo, None);
                self.close_phrase();
            }
            Err(error) => {
                if let Some(ed) = self.phrase.as_mut() {
                    ed.error = Some(error);
                    ed.confirm_delete = false;
                }
            }
        }
    }

    /// 撤销最近一步短语改动；文件被外部改动过时拒绝覆盖并重载。
    pub(super) fn undo_phrases(&mut self) {
        if !self.phrase_undo.can_undo() {
            return;
        }
        if phrases_path(&self.path).exists() {
            let disk = load_phrases(&self.path);
            if disk != self.config.custom_phrases {
                self.set_loaded_phrases(disk);
                self.phrase_undo.clear();
                self.phrase_undo.set_notice(tr("phrases.changed_elsewhere"));
                return;
            }
        }
        let Some(patch) = self.phrase_undo.pop(tr("table.undone")) else {
            return;
        };
        let mut list = self.config.custom_phrases.clone();
        let mut ids = self.phrase_ids.clone();
        match patch {
            PhraseUndo::RestoreDeleted(mut items) => {
                items.sort_by_key(|(index, _)| *index);
                for (index, phrase) in items {
                    let pos = index.min(list.len());
                    list.insert(pos, phrase);
                    let id = self.alloc_row_id();
                    ids.insert(pos.min(ids.len()), id);
                }
            }
            PhraseUndo::RemoveInserted(mut indices) => {
                indices.sort_unstable();
                indices.dedup();
                for index in indices.into_iter().rev() {
                    if index < list.len() {
                        list.remove(index);
                    }
                    if index < ids.len() {
                        ids.remove(index);
                    }
                }
            }
            PhraseUndo::Replace { index, previous } => {
                if index < list.len() {
                    list[index] = previous;
                }
            }
            PhraseUndo::SetEnabled(changes) => {
                for (index, enabled) in changes {
                    if let Some(item) = list.get_mut(index) {
                        item.enabled = enabled;
                    }
                }
            }
        }
        if let Err(error) = self.write_phrases(&list) {
            self.phrase_undo.set_notice(error);
            return;
        }
        self.phrase_ids = ids;
        self.phrase_table.clear();
    }

    /// 卡片里填的这一条；权重不在范围内时报错。
    fn phrase_draft(&self, editor: &PhraseEditor) -> Result<CustomPhrase, String> {
        let field = |id| {
            self.fields
                .get(&id)
                .map(|edit: &TextEdit| edit.text().to_owned())
                .unwrap_or_default()
        };
        let comment = field(FieldId::PhraseComment);
        let comment = comment.trim();
        let weight = if self.phrase_has_rivals(editor) {
            parse_weight(&field(FieldId::PhraseWeight))?
        } else {
            parse_weight(&field(FieldId::PhraseWeight)).unwrap_or(DEFAULT_WEIGHT)
        };
        Ok(CustomPhrase {
            code: field(FieldId::PhraseCode).trim().to_owned(),
            text: field(FieldId::PhraseText),
            weight,
            enabled: editor.enabled,
            position: editor.position.filter(|&p| p > 1),
            comment: (!comment.is_empty()).then(|| comment.to_owned()),
        })
    }

    /// 选一个导出的短语文件，短语并进现有的；同码同文本的不重复加。
    pub(super) fn import_phrases(&mut self) {
        let Some(source) = self
            .file_dialog()
            .set_title(tr("phrases.import_title"))
            .add_filter(
                tr("phrases.file_filter"),
                &["tsv", "txt", "yaml", "yml", "toml"],
            )
            .add_filter(tr("import.all_files"), &["*"])
            .pick_file()
        else {
            return;
        };
        let result = std::fs::read_to_string(&source)
            .map_err(|error| tr_args("phrases.cant_read", &[("error", &error)]))
            .and_then(|text| import_phrases(&text))
            .and_then(|(imported, mut skipped)| {
                self.refresh_phrases();
                let before_len = self.config.custom_phrases.len();
                let (list, added, existing, overflow, limit_reason) =
                    merge_imported_capped(&self.config.custom_phrases, imported);
                if let Some(reason) = limit_reason {
                    skipped.extend(std::iter::repeat_n(reason, overflow));
                }
                if added > 0 {
                    self.write_phrases(&list)?;
                    let added_indices: Vec<usize> = (before_len..list.len()).collect();
                    for _ in 0..added_indices.len() {
                        let id = self.alloc_row_id();
                        self.phrase_ids.push(id);
                    }
                    let mut summary =
                        tr_args("phrases.added", &[("n", &group_digits(added as u64))]);
                    if existing > 0 {
                        summary.push_str(&tr_args(
                            "phrases.existing",
                            &[("n", &group_digits(existing as u64))],
                        ));
                    }
                    if let Some(first) = skipped.first() {
                        summary.push_str(&tr_args(
                            "phrases.skipped",
                            &[("n", &group_digits(skipped.len() as u64)), ("first", first)],
                        ));
                    }
                    self.phrase_undo
                        .push(PhraseUndo::RemoveInserted(added_indices), Some(summary));
                    return Ok(None);
                }
                let mut summary = tr_args("phrases.added", &[("n", &group_digits(added as u64))]);
                if existing > 0 {
                    summary.push_str(&tr_args(
                        "phrases.existing",
                        &[("n", &group_digits(existing as u64))],
                    ));
                }
                if let Some(first) = skipped.first() {
                    summary.push_str(&tr_args(
                        "phrases.skipped",
                        &[("n", &group_digits(skipped.len() as u64)), ("first", first)],
                    ));
                }
                Ok(Some(summary))
            });
        match result {
            Ok(Some(msg)) => self.phrase_undo.set_notice(msg),
            Ok(None) => {}
            Err(error) => self.phrase_undo.set_notice(error),
        }
    }

    /// 全部短语（含关着的）存成一个文件：按扩展名自动选 `.tsv` 或 `.toml`。
    pub(super) fn export_phrases(&mut self) {
        let phrases = &self.config.custom_phrases;
        if phrases.is_empty() {
            self.phrase_undo.set_notice(tr("phrases.nothing_to_export"));
            return;
        }
        let name = tr_args(
            "phrases.file_name",
            &[("date", &jiff::ZonedDateTime::now().date())],
        );
        let Some(target) = self
            .file_dialog()
            .set_title(tr("phrases.export_title"))
            .set_file_name(&name)
            .add_filter(tr("phrases.file_filter"), &["tsv", "toml"])
            .save_file()
        else {
            return;
        };
        let is_toml = target
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"));
        let content = if is_toml {
            export_phrases(phrases)
        } else {
            export_phrases_tsv(phrases)
        };
        let notice = match std::fs::write(&target, content) {
            Ok(()) => tr_args(
                "phrases.exported",
                &[
                    ("n", &group_digits(phrases.len() as u64)),
                    ("path", &target.display()),
                ],
            ),
            Err(error) => tr_args("phrases.cant_write", &[("error", &error)]),
        };
        self.phrase_undo.set_notice(notice);
    }

    /// 短语文件变过就重读：设置窗口开着时，候选右键「置顶」可能已经改过它。
    pub(super) fn refresh_phrases(&mut self) {
        let path = phrases_path(&self.path);
        // 先取戳再读：读的途中又变了的，下次对不上会再读
        let stamp = file_stamp(&path);
        if stamp == self.phrases_stamp {
            return;
        }
        self.phrases_stamp = stamp;
        if path.exists() {
            let loaded = load_phrases(&self.path);
            if loaded != self.config.custom_phrases {
                self.set_loaded_phrases(loaded);
            }
        }
    }

    /// 整份写回之前先跟上文件（候选右键「置顶」可能刚加过一条），返回 `indices` 这几条现在的下标；文件里已经没有的略过。
    fn reread_phrases(&mut self, indices: &[usize]) -> Vec<usize> {
        let targets: Vec<(usize, CustomPhrase)> = indices
            .iter()
            .filter_map(|&index| Some((index, self.config.custom_phrases.get(index)?.clone())))
            .collect();
        self.refresh_phrases();
        let list = &self.config.custom_phrases;
        targets
            .into_iter()
            .filter_map(|(index, target)| {
                if list.get(index) == Some(&target) {
                    Some(index)
                } else {
                    list.iter().position(|phrase| *phrase == target)
                }
            })
            .collect()
    }

    /// 换成文件里读来的；撤销记录按下标记，列表换了就对不上，一并作废。
    fn set_loaded_phrases(&mut self, loaded: Vec<CustomPhrase>) {
        self.phrase_undo.clear();
        self.config.custom_phrases = loaded;
        self.phrase_ids = (0..self.config.custom_phrases.len())
            .map(|_| self.alloc_row_id())
            .collect();
        self.phrase_table.clear();
    }

    pub(super) fn write_phrases(&mut self, list: &[CustomPhrase]) -> Result<(), String> {
        Config::set_custom_phrases(&self.path, list)?;
        self.config.custom_phrases = list.to_vec();
        Ok(())
    }
}

/// 导入合并时按 `MAX_PHRASES` 截断，避免已有少量短语再导入满额词表时整批被拒。
fn merge_imported_capped(
    base: &[CustomPhrase],
    imported: Vec<CustomPhrase>,
) -> (Vec<CustomPhrase>, usize, usize, usize, Option<String>) {
    let total = imported.len();
    let (mut list, raw_added) = merge_imported(base, imported);
    let existing = total.saturating_sub(raw_added);
    let overflow = list.len().saturating_sub(MAX_PHRASES);
    let limit_reason = if overflow > 0 {
        let reason = validate_phrases(&list)
            .err()
            .unwrap_or_else(|| MAX_PHRASES.to_string());
        list.truncate(MAX_PHRASES);
        Some(reason)
    } else {
        None
    };
    let added = raw_added.saturating_sub(overflow);
    (list, added, existing, overflow, limit_reason)
}
