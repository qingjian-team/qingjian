//! 中文词条释义表的内置管理（搜索、分页、新增/编辑/删除、导入/导出、外部编辑与清空）。

use bamboo_slip::TextEdit;
use qingjian_platform::{
    clear_chinese_glossary, import_chinese_glossary, load_chinese_glossary, save_chinese_glossary,
};

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::message::FieldId;

/// 每页显示的中文词条释义条数（万级词表仍只构建常数级 UI 节点）。
pub const GLOSS_PAGE_SIZE: usize = 50;

/// 正在新增或编辑的一条中文词条释义。
#[derive(Debug, Clone)]
pub struct GlossEditor {
    /// 编辑时的原词条（改名时需删除旧键）；`None` 表示新增。
    pub original_word: Option<String>,

    /// 校验或写入失败的原因。
    pub error: Option<String>,

    /// 「删除」点过一次，等第二次确认。
    pub confirm_delete: bool,
}

impl GlossEditor {
    pub fn new() -> Self {
        Self {
            original_word: None,
            error: None,
            confirm_delete: false,
        }
    }

    pub fn edit(word: String) -> Self {
        Self {
            original_word: Some(word),
            error: None,
            confirm_delete: false,
        }
    }
}

impl Settings {
    /// 进入或退出「候选 → 中文词条释义」管理子视图；进入时重读磁盘文件，保证外部编辑立即可见。
    pub(super) fn set_chinese_gloss_view(&mut self, open: bool) {
        self.chinese_gloss_open = open;
        self.close_gloss();
        if open {
            self.reload_chinese_gloss();
            self.chinese_gloss_page = 0;
        }
    }

    /// 重读 `chinese-gloss.tsv` 到内存缓存并同步条数。
    pub(super) fn reload_chinese_gloss(&mut self) {
        let glossary = load_chinese_glossary(&self.path);
        self.chinese_gloss_entries = glossary.sorted_entries();
        self.chinese_gloss_count = self.chinese_gloss_entries.len();
    }

    /// 按搜索词筛选中文词条释义，返回 `chinese_gloss_entries` 下标。
    /// 词条完全命中排最前，其次词条前缀命中，最后词条或释义包含命中。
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

    /// 打开新增（`None`）或编辑（`Some(word)`）词条释义弹窗。
    pub(super) fn open_gloss(&mut self, word: Option<String>) {
        let (editor, init_word, init_gloss) = match word {
            Some(target) => {
                let gloss = self
                    .chinese_gloss_entries
                    .iter()
                    .find(|(w, _)| *w == target)
                    .map(|(_, g)| g.clone())
                    .unwrap_or_default();
                (GlossEditor::edit(target.clone()), target, gloss)
            }
            None => (GlossEditor::new(), String::new(), String::new()),
        };
        self.fields
            .insert(FieldId::GlossWord, TextEdit::new(init_word));
        self.fields
            .insert(FieldId::GlossText, TextEdit::multiline(init_gloss));
        self.gloss_editor = Some(editor);
    }

    pub(super) fn close_gloss(&mut self) {
        self.gloss_editor = None;
        self.fields.remove(&FieldId::GlossWord);
        self.fields.remove(&FieldId::GlossText);
    }

    /// 保存或删除弹窗中的中文词条释义：先重读磁盘最新表再合并写回，避免覆盖外部编辑。
    pub(super) fn save_gloss(&mut self, delete: bool) {
        let Some(editor) = self.gloss_editor.clone() else {
            return;
        };
        let mut glossary = load_chinese_glossary(&self.path);
        if delete {
            if let Some(orig) = &editor.original_word {
                glossary.remove(orig);
            }
        } else {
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
                if let Some(ed) = self.gloss_editor.as_mut() {
                    ed.error = Some(tr("candidates.chinese_gloss_word_empty").to_owned());
                    ed.confirm_delete = false;
                }
                return;
            }
            if text.is_empty() {
                if let Some(ed) = self.gloss_editor.as_mut() {
                    ed.error = Some(tr("candidates.chinese_gloss_text_empty").to_owned());
                    ed.confirm_delete = false;
                }
                return;
            }
            if let Some(orig) = &editor.original_word
                && orig != &word
            {
                glossary.remove(orig);
            }
            glossary.insert(word, text);
        }

        match save_chinese_glossary(&self.path, &glossary) {
            Ok(()) => {
                self.chinese_gloss_entries = glossary.sorted_entries();
                self.chinese_gloss_count = self.chinese_gloss_entries.len();
                self.close_gloss();
            }
            Err(error) => {
                if let Some(ed) = self.gloss_editor.as_mut() {
                    ed.error = Some(error);
                    ed.confirm_delete = false;
                }
            }
        }
    }

    /// 导入自定义中文词条释义表（UTF-8 TSV，`词条<Tab>释义`），与现有表合并保存。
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
        let result = std::fs::read_to_string(&source)
            .map_err(|error| tr_args("phrases.cant_read", &[("error", &error)]))
            .and_then(|text| import_chinese_glossary(&self.path, &text))
            .map(|(changed, skipped, total)| {
                self.reload_chinese_gloss();
                let mut summary = tr_args(
                    "candidates.chinese_gloss_imported",
                    &[("n", &changed), ("total", &total)],
                );
                if skipped > 0 {
                    summary.push_str(&tr_args(
                        "candidates.chinese_gloss_skipped",
                        &[("n", &skipped)],
                    ));
                }
                summary
            });
        self.notice = Some(("chinese-gloss", result.unwrap_or_else(|error| error)));
    }

    /// 导出全部中文词条释义为 UTF-8 TSV。
    pub(super) fn export_chinese_gloss(&mut self) {
        let glossary = load_chinese_glossary(&self.path);
        if glossary.is_empty() {
            self.notice = Some((
                "chinese-gloss",
                tr("candidates.chinese_gloss_nothing_to_export").to_owned(),
            ));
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
                &[("n", &glossary.len()), ("path", &target.display())],
            ),
            Err(error) => tr_args("phrases.cant_write", &[("error", &error)]),
        };
        self.notice = Some(("chinese-gloss", notice));
    }

    /// 清空已导入的中文词条释义表。
    pub(super) fn clear_chinese_gloss(&mut self) {
        let notice = match clear_chinese_glossary(&self.path) {
            Ok(()) => {
                self.reload_chinese_gloss();
                self.chinese_gloss_page = 0;
                tr("candidates.chinese_gloss_cleared").to_owned()
            }
            Err(error) => tr_args("phrases.cant_write", &[("error", &error)]),
        };
        self.notice = Some(("chinese-gloss", notice));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_edit_rename_search_and_delete_chinese_gloss() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-chinese-gloss-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::load(dir.join("config.toml"));
        settings.set_chinese_gloss_view(true);
        assert_eq!(settings.chinese_gloss_count, 0);

        // 新增两条
        settings.open_gloss(None);
        settings
            .fields
            .insert(FieldId::GlossWord, TextEdit::new("恰纳加菜"));
        settings.fields.insert(
            FieldId::GlossText,
            TextEdit::multiline("〔~ 土耳其的一个地方，特洛伊遗址所在地〕"),
        );
        settings.save_gloss(false);
        assert!(settings.gloss_editor.is_none());
        assert_eq!(settings.chinese_gloss_count, 1);

        settings.open_gloss(None);
        settings
            .fields
            .insert(FieldId::GlossWord, TextEdit::new("恰纳"));
        settings
            .fields
            .insert(FieldId::GlossText, TextEdit::multiline("简称"));
        settings.save_gloss(false);
        assert_eq!(settings.chinese_gloss_count, 2);

        // 搜索精准优先：搜「恰纳」时完全匹配排第 1，前缀匹配排第 2
        settings
            .fields
            .insert(FieldId::GlossSearch, TextEdit::new("恰纳"));
        let hits = settings.matching_gloss_indices();
        assert_eq!(hits.len(), 2);
        assert_eq!(settings.chinese_gloss_entries[hits[0]].0, "恰纳");
        assert_eq!(settings.chinese_gloss_entries[hits[1]].0, "恰纳加菜");

        // 编辑改名：把「恰纳」改成「青简」
        settings.open_gloss(Some("恰纳".to_owned()));
        settings
            .fields
            .insert(FieldId::GlossWord, TextEdit::new("青简"));
        settings
            .fields
            .insert(FieldId::GlossText, TextEdit::multiline("开源输入法"));
        settings.save_gloss(false);
        let reloaded = load_chinese_glossary(&settings.path);
        assert_eq!(reloaded.get("恰纳"), None);
        assert_eq!(reloaded.get("青简"), Some("开源输入法"));
        assert_eq!(reloaded.len(), 2);

        // 删除一条
        settings.open_gloss(Some("青简".to_owned()));
        settings.save_gloss(true);
        assert_eq!(settings.chinese_gloss_count, 1);
        assert_eq!(load_chinese_glossary(&settings.path).get("青简"), None);

        let _ = std::fs::remove_dir_all(dir);
    }
}
