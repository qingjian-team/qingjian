//! 「输入习惯」页的状态与操作：查看、按类型筛选、搜索、删除、50 步完整快照撤销、全部清空，以及 `.qjz` 导入导出。

use std::path::PathBuf;

use bamboo_slip::{TableEvent, TableState};
use qingjian_core::Learner;
use qingjian_format::{FormatError, Kind as FormatKind};
use qingjian_learning::{
    FrequencyLearner, HabitEntry, HabitKind, HabitSnapshot, ImportHabitsDelta, LearningError,
};

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::library;
use crate::message::{FieldId, Popup};
use crate::stats::group_digits;

/// 单步撤销记录：删除一条或多条时保留完整快照（含次数、日期、选择与 n-gram 转移），导入时记下它带来的变化。
#[derive(Debug, Clone)]
pub enum LearnedUndo {
    Restore(Vec<HabitSnapshot>),
    Import(Box<ImportHabitsDelta>),
}

impl Settings {
    /// 进「词库与短语」或「输入习惯」页时跟上磁盘上的学习数据（输入法刚写下的新词）；没变就不重列。
    pub(super) fn refresh_learned(&mut self) {
        let Some(path) = self.learning_path.clone() else {
            self.learned = None;
            self.learned_entries.clear();
            self.learned_ids.clear();
            return;
        };
        if self.learned.is_none() {
            let Some((learner, entries)) = self
                .habits_job
                .take()
                .or_else(|| crate::jobs::habits::load(&path))
            else {
                return;
            };
            self.learned = Some(learner);
            self.set_learned_entries(entries);
        }
        if self
            .learned
            .as_mut()
            .is_some_and(FrequencyLearner::sync_from_disk)
        {
            self.relist_learned();
        }
    }

    /// 内存里的学习数据变了（删除、撤销、导入），重新列一遍。
    fn relist_learned(&mut self) {
        let Some(learner) = self.learned.as_mut() else {
            return;
        };
        let _ = learner.sync_from_disk();
        let entries = learner.list_habits(&library::reference_dictionaries());
        self.set_learned_entries(entries);
    }

    fn set_learned_entries(&mut self, entries: Vec<HabitEntry>) {
        self.learned_entries = entries;
        self.rebuild_learned_ids();
        self.learned_table.retain_valid(&self.learned_ids);
        if self.learned_filter == Some(HabitKind::CloudBlocked) && !self.has_cloud_blocked() {
            self.learned_filter = None;
        }
    }

    /// 已有多少条「已删除的联想」记录：有记录时才在分类下拉里列出这一类。
    pub fn has_cloud_blocked(&self) -> bool {
        self.learned_entries
            .iter()
            .any(|entry| entry.kind == HabitKind::CloudBlocked)
    }

    /// 分类下拉的选项（`None` 表示「全部」）。
    pub fn learned_kind_options(&self) -> Vec<Option<HabitKind>> {
        let mut opts = vec![
            None,
            Some(HabitKind::Made),
            Some(HabitKind::Chosen),
            Some(HabitKind::English),
            Some(HabitKind::Demoted),
            Some(HabitKind::Typo),
        ];
        if self.has_cloud_blocked() || self.learned_filter == Some(HabitKind::CloudBlocked) {
            opts.push(Some(HabitKind::CloudBlocked));
        }
        opts
    }

    /// 当前筛选 + 搜索条件下的可见行下标列表（指向 `self.learned_entries`）：词或输入完全匹配的排最前，其次前缀，再其次包含。
    pub fn visible_learned_indices(&self) -> Vec<usize> {
        let query = self
            .fields
            .get(&FieldId::LearnedSearch)
            .map(|edit| edit.text().trim().to_ascii_lowercase())
            .unwrap_or_default();
        let compact_query = query.replace(' ', "");
        let mut ranked: Vec<(u8, usize)> = self
            .learned_entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.learned_filter.is_none_or(|kind| entry.kind == kind))
            .filter_map(|(index, entry)| {
                if query.is_empty() {
                    return Some((0, index));
                }
                let word = entry.word.to_ascii_lowercase();
                let keys = entry.keys.to_ascii_lowercase().replace(' ', "");
                let rank = if word == query || keys == compact_query {
                    0
                } else if word.starts_with(&query) || keys.starts_with(&compact_query) {
                    1
                } else if word.contains(&query) || keys.contains(&compact_query) {
                    2
                } else {
                    return None;
                };
                Some((rank, index))
            })
            .collect();
        ranked.sort_by_key(|(rank, _)| *rank);
        ranked.into_iter().map(|(_, index)| index).collect()
    }

    /// 处理输入习惯表格事件。
    pub(super) fn handle_learned_table(&mut self, event: TableEvent) {
        let visible = self.visible_learned_indices();
        let visible_ids: Vec<u64> = visible.iter().map(|&idx| self.learned_ids[idx]).collect();
        match event {
            TableEvent::ClickRow { index, modifiers } => {
                self.learned_table.click(&visible_ids, index, modifiers);
            }
            TableEvent::ToggleRowSelect { index, modifiers } => {
                self.learned_table
                    .toggle_select(&visible_ids, index, modifiers);
            }
            TableEvent::ToggleSelectAll => {
                self.learned_table.toggle_select_all(&visible_ids);
            }
            TableEvent::KeyStep { delta, shift } => {
                self.learned_table.step(&visible_ids, delta, shift);
            }
            TableEvent::SelectAll => {
                self.learned_table.select_all(&visible_ids);
            }
            TableEvent::ClearSelection => {
                self.learned_table.clear();
            }
            TableEvent::RowAction(vis_idx) => {
                if let Some(&idx) = visible.get(vis_idx) {
                    self.menu = Some(Popup::LearnedRow(self.learned_ids[idx], idx));
                }
            }
            TableEvent::DeleteRow(vis_idx) => {
                if let Some(&idx) = visible.get(vis_idx) {
                    self.delete_learned(&[idx]);
                }
            }
            TableEvent::DeleteSelected => {
                let selected: Vec<usize> = visible
                    .iter()
                    .copied()
                    .filter(|&idx| self.learned_table.is_selected(self.learned_ids[idx]))
                    .collect();
                if selected.len() == 1 {
                    self.delete_learned(&selected);
                } else if selected.len() > 1 {
                    self.learned_delete_confirm = Some(selected);
                }
            }
            TableEvent::Undo => self.undo_learned(),
            TableEvent::DoubleClickRow { .. }
            | TableEvent::OpenSelected
            | TableEvent::ToggleRowEnabled(_)
            | TableEvent::BatchEnable(_) => {}
        }
    }

    /// 确认批量删除弹窗。
    pub(super) fn confirm_delete_learned(&mut self) {
        if let Some(indices) = self.learned_delete_confirm.take() {
            self.delete_learned(&indices);
        }
    }

    /// 删除指定下标的习惯条目，保存并记录完整快照供 50 步撤销。
    pub(super) fn delete_learned(&mut self, indices: &[usize]) {
        if indices.is_empty() {
            return;
        }
        let mut unique: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&idx| idx < self.learned_entries.len())
            .collect();
        unique.sort_unstable();
        unique.dedup();
        if unique.is_empty() {
            return;
        }
        let first_word = self.learned_entries[unique[0]].word.clone();
        let keys: Vec<_> = unique
            .iter()
            .map(|&idx| self.learned_entries[idx].key.clone())
            .collect();

        let Some(learner) = self.learned.as_mut() else {
            return;
        };
        let _ = learner.sync_from_disk();
        let mut snapshots = Vec::new();
        for key in &keys {
            if let Some(snap) = learner.remove_habit(key) {
                snapshots.push(snap);
            }
        }
        if snapshots.is_empty() {
            self.relist_learned();
            return;
        }
        learner.flush();
        let removed_count = snapshots.len();
        let notice = if removed_count == 1 {
            tr_args("common.deleted_one", &[("name", &first_word)])
        } else {
            tr_args(
                "common.deleted",
                &[("n", &group_digits(removed_count as u64))],
            )
        };
        self.learned_undo
            .push(LearnedUndo::Restore(snapshots), Some(notice));
        self.learned_table.clear();
        self.relist_learned();
    }

    /// 撤销一步删除或导入。
    pub(super) fn undo_learned(&mut self) {
        let Some(step) = self.learned_undo.pop(tr("table.undone")) else {
            return;
        };
        let Some(learner) = self.learned.as_mut() else {
            return;
        };
        let _ = learner.sync_from_disk();
        match step {
            LearnedUndo::Restore(snapshots) => {
                learner.restore_habits(&snapshots);
            }
            LearnedUndo::Import(delta) => {
                learner.undo_import(&delta);
            }
        }
        learner.flush();
        self.learned_table.clear();
        self.relist_learned();
    }

    /// 确认清空全部输入习惯（清空不能撤销，清空撤销栈）。
    pub(super) fn confirm_clear_learned(&mut self) {
        self.learned_clear_confirm = false;
        let Some(learner) = self.learned.as_mut() else {
            return;
        };
        match learner.clear_all() {
            Ok(()) => {
                self.learned_undo.clear();
                self.learned_undo.set_notice(tr("learned.cleared"));
                self.learned_entries.clear();
                self.learned_ids.clear();
                self.learned_table = TableState::default();
                self.learned_filter = None;
            }
            Err(error) => {
                self.learned_undo
                    .set_notice(tr_args("learned.clear_failed", &[("error", &error)]));
            }
        }
    }

    /// 选文件导出 `.qjz` 输入习惯（macOS 顶部 / Windows 标题栏显示隐私提醒）。
    pub(super) fn export_learned(&mut self) {
        if self.learned_entries.is_empty() {
            self.learned_undo
                .set_notice(tr("learned.nothing_to_export"));
            return;
        }
        let today = jiff::ZonedDateTime::now().date().to_string();
        let file_name = tr_args("learned.export_file", &[("date", &today)]);
        let title = if cfg!(target_os = "macos") {
            tr("learned.export_info")
        } else {
            tr("learned.export_title")
        };
        let Some(path) = self
            .file_dialog()
            .set_title(title)
            .set_file_name(&file_name)
            .add_filter(tr("learned.file_filter"), &["qjz"])
            .save_file()
        else {
            return;
        };
        let Some(learner) = self.learned.as_mut() else {
            return;
        };
        match learner.export_qjz(&path) {
            Ok(count) => {
                let display = path.display().to_string();
                self.learned_undo.set_notice(tr_args(
                    "learned.exported",
                    &[("n", &group_digits(count as u64)), ("path", &display)],
                ));
            }
            Err(error) => {
                self.learned_undo
                    .set_notice(tr_args("learned.export_failed", &[("error", &error)]));
            }
        }
    }

    /// 选文件导入 `.qjz` 输入习惯，合并后落盘并记入撤销栈。
    pub(super) fn import_learned(&mut self) {
        let Some(path) = self
            .file_dialog()
            .set_title(tr("learned.import_title"))
            .add_filter(tr("learned.file_filter"), &["qjz"])
            .pick_file()
        else {
            return;
        };
        self.import_learned_from_path(&path);
    }

    pub(super) fn import_learned_from_path(&mut self, path: &std::path::Path) {
        let Some(learner) = self.learned.as_mut() else {
            return;
        };
        match learner.import_qjz(path) {
            Ok((report, delta)) => {
                learner.flush();
                let notice = if report.existing > 0 {
                    tr_args(
                        "common.merged",
                        &[
                            ("n", &group_digits(report.added as u64)),
                            ("existing", &group_digits(report.existing as u64)),
                        ],
                    )
                } else {
                    tr_args(
                        "phrases.added",
                        &[("n", &group_digits(report.added as u64))],
                    )
                };
                self.learned_undo
                    .push(LearnedUndo::Import(Box::new(delta)), Some(notice));
                self.learned_table.clear();
                self.relist_learned();
            }
            Err(LearningError::Format(FormatError::WrongKind { found, .. })) => {
                let msg = match FormatKind::from_code(found) {
                    Some(FormatKind::Dictionary) => tr("learned.wrong_kind_dict"),
                    Some(FormatKind::Glossary) => tr("learned.wrong_kind_glossary"),
                    Some(FormatKind::AuxCodeTable | FormatKind::CodeTable) => {
                        tr("learned.wrong_kind_code")
                    }
                    _ => tr("learned.wrong_kind_other"),
                };
                self.learned_undo.set_notice(msg);
            }
            Err(error) => {
                self.learned_undo
                    .set_notice(tr_args("learned.import_failed", &[("error", &error)]));
            }
        }
    }

    fn rebuild_learned_ids(&mut self) {
        let count = self.learned_entries.len();
        self.learned_ids.clear();
        self.learned_ids.reserve(count);
        for _ in 0..count {
            let id = self.alloc_row_id();
            self.learned_ids.push(id);
        }
    }
}

/// 分类的界面显示名。
pub fn habit_kind_label(kind: Option<HabitKind>) -> &'static str {
    match kind {
        None => tr("learned.all"),
        Some(HabitKind::Made) => tr("learned.kind_made"),
        Some(HabitKind::Chosen) => tr("learned.kind_chosen"),
        Some(HabitKind::English) => tr("learned.kind_english"),
        Some(HabitKind::Demoted) => tr("learned.kind_lowered"),
        Some(HabitKind::Typo) => tr("learned.kind_typo"),
        Some(HabitKind::CloudBlocked) => tr("learned.kind_cloud"),
    }
}

/// unix 天数格式化为 `YYYY-MM-DD`，无日期时返回空串。
pub fn format_habit_day(day: Option<u64>) -> String {
    let Some(day) = day else {
        return String::new();
    };
    let secs = i64::try_from(day.saturating_mul(86_400)).unwrap_or(0);
    jiff::Timestamp::from_second(secs)
        .map(|ts| {
            ts.to_zoned_datetime(jiff::tz::TimeZone::UTC)
                .date()
                .to_string()
        })
        .unwrap_or_default()
}

/// 定位当前设置对应的学习数据文件路径：生产走用户数据目录，测试走配置同目录的 `learning/user.tsv`。
pub(super) fn default_learning_path(config_path: &std::path::Path) -> Option<PathBuf> {
    if cfg!(test) {
        Some(config_path.with_file_name("learning").join("user.tsv"))
    } else {
        crate::system::paths::user_dirs().map(|dirs| dirs.learning().join("user.tsv"))
    }
}

#[cfg(test)]
mod tests {
    use bamboo_slip::{App, TextEdit};
    use qingjian_core::{Candidate, Learner};
    use qingjian_learning::FrequencyLearner;

    use crate::message::{FieldId, Message};
    use crate::page_id::PageId;
    use crate::settings::Settings;

    fn candidate(text: &str) -> Candidate {
        Candidate {
            text: text.to_owned(),
            kind: qingjian_core::CandidateKind::Chinese,
            syllables: Vec::new(),
            reading: None,
            translation: None,
            aux_code: None,
            comment: None,
            misreading: Vec::new(),
        }
    }

    #[test]
    fn learned_delete_undo_import_and_clear_round_trip() {
        let dir =
            std::env::temp_dir().join(format!("qingjian-settings-learned-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let learning_dir = dir.join("learning");
        std::fs::create_dir_all(&learning_dir).unwrap();
        let user_tsv = learning_dir.join("user.tsv");

        let mut seed = FrequencyLearner::from_path(&user_tsv).unwrap();
        seed.learn_word("测试词", &["ce".into(), "shi".into(), "ci".into()]);
        seed.record(&candidate("测试词"));
        seed.learn_english("Rust");
        seed.block_cloud("不要这条联想");
        seed.flush();

        let mut settings = Settings::load(dir.join("config.toml"));
        settings.update(Message::Page(PageId::Learned));
        assert_eq!(settings.learned_entries.len(), 3);
        assert!(settings.has_cloud_blocked());

        // 单条删除 + 撤销
        let idx = settings
            .learned_entries
            .iter()
            .position(|e| e.word == "测试词")
            .unwrap();
        settings.update(Message::DeleteLearnedDirect(vec![idx]));
        assert_eq!(settings.learned_entries.len(), 2);
        assert!(!settings.learned_entries.iter().any(|e| e.word == "测试词"));

        settings.update(Message::Undo);
        assert_eq!(settings.learned_entries.len(), 3);
        assert!(settings.learned_entries.iter().any(|e| e.word == "测试词"));

        // 导出 .qjz → 清空 → 再导入
        let archive = dir.join("export.qjz");
        settings
            .learned
            .as_mut()
            .unwrap()
            .export_qjz(&archive)
            .unwrap();

        settings.update(Message::ConfirmClearLearned);
        assert!(settings.learned_entries.is_empty());
        assert!(!settings.learned_undo.can_undo(), "清空后不可撤销");

        settings.import_learned_from_path(&archive);
        assert_eq!(settings.learned_entries.len(), 3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 搜索时词或输入完全匹配的排最前，其次开头匹配，再其次包含。
    #[test]
    fn search_puts_exact_matches_first() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-learned-search-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("learning")).unwrap();
        let mut seed = FrequencyLearner::from_path(dir.join("learning/user.tsv")).unwrap();
        for word in ["a rust", "rusty", "rust"] {
            seed.learn_english(word);
        }
        seed.flush();

        let mut settings = Settings::load(dir.join("config.toml"));
        settings.update(Message::Page(PageId::Learned));
        settings
            .fields
            .insert(FieldId::LearnedSearch, TextEdit::new("Rust"));
        let found: Vec<&str> = settings
            .visible_learned_indices()
            .into_iter()
            .map(|index| settings.learned_entries[index].word.as_str())
            .collect();
        assert_eq!(found, ["rust", "rusty", "a rust"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 后台读好的直接用上；之后输入法写下的新词，再进页时看得到。
    #[test]
    fn habits_loaded_in_background_follow_later_changes_on_disk() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-learned-background-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("learning")).unwrap();
        let user_tsv = dir.join("learning/user.tsv");
        let mut typing = FrequencyLearner::from_path(&user_tsv).unwrap();
        typing.learn_english("first");
        typing.flush();

        let mut settings = Settings::load(dir.join("config.toml"));
        settings.habits_job.start(user_tsv);
        settings.update(Message::Page(PageId::Words));
        assert_eq!(settings.learned_entries.len(), 1);
        let ids = settings.learned_ids.clone();
        settings.update(Message::Page(PageId::Learned));
        assert_eq!(settings.learned_ids, ids, "没变就不重列");

        typing.learn_english("second");
        typing.flush();
        settings.update(Message::Page(PageId::Words));
        assert_eq!(settings.learned_entries.len(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
