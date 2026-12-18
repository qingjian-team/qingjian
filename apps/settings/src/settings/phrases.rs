//! 自定义短语的编辑卡片（打开、关闭、存回独立文件）、导入导出与中文词条释义表管理。

use bamboo_slip::TextEdit;
use qingjian_core::CustomPhrase;
use qingjian_core::custom_phrase::{
    DEFAULT_WEIGHT, MAX_PHRASES, POSITIONS, WEIGHTS, merge_imported, parse_position, parse_weight,
    validate_phrases,
};
use qingjian_platform::{
    Config, clear_chinese_glossary, export_phrases, export_phrases_tsv, import_chinese_glossary,
    import_phrases, load_chinese_glossary, load_phrases, phrases_path,
};

use super::Settings;
use crate::i18n::{tr, tr_args};
use crate::message::{FieldId, PhraseSearchMode};
use crate::phrase_editor::PhraseEditor;

/// 每页显示的短语条数（10 万条级仍只构建常数级 UI 节点）。
pub const PHRASE_PAGE_SIZE: usize = 50;

impl Settings {
    /// 按当前页内搜索词与搜索模式筛选短语，返回原列表下标（保留编辑/删除所需的真实下标）。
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
        self.config
            .custom_phrases
            .iter()
            .enumerate()
            .filter_map(|(index, phrase)| {
                let matched = match self.phrase_search_mode {
                    PhraseSearchMode::Exact => phrase.code.eq_ignore_ascii_case(&needle),
                    PhraseSearchMode::Fuzzy => {
                        phrase.code.contains(&needle)
                            || phrase.text.to_lowercase().contains(&needle)
                            || phrase
                                .comment
                                .as_deref()
                                .is_some_and(|c| c.to_lowercase().contains(&needle))
                    }
                };
                matched.then_some(index)
            })
            .collect()
    }

    pub(super) fn open_phrase(&mut self, index: Option<usize>) {
        let (editor, code, weight, position, comment, text) =
            match index.and_then(|i| Some((i, self.config.custom_phrases.get(i)?))) {
                Some((i, phrase)) => (
                    PhraseEditor::edit(i, phrase),
                    phrase.code.clone(),
                    phrase.weight,
                    phrase.position.map(|p| p.to_string()).unwrap_or_default(),
                    phrase.comment.clone().unwrap_or_default(),
                    phrase.text.clone(),
                ),
                None => (
                    PhraseEditor::new(),
                    String::new(),
                    DEFAULT_WEIGHT,
                    String::new(),
                    String::new(),
                    String::new(),
                ),
            };
        self.fields.insert(FieldId::PhraseCode, TextEdit::new(code));
        self.fields
            .insert(FieldId::PhraseWeight, TextEdit::new(weight.to_string()));
        self.fields
            .insert(FieldId::PhrasePosition, TextEdit::new(position));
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
        self.fields.remove(&FieldId::PhrasePosition);
        self.fields.remove(&FieldId::PhraseComment);
        self.fields.remove(&FieldId::PhraseText);
    }

    /// 步进调整弹窗中的候选位置：空 ↔ 1 ↔ 2 … ↔ 9。
    pub(super) fn step_phrase_position(&mut self, delta: i32) {
        let min = *POSITIONS.start() as i64;
        let max = *POSITIONS.end() as i64;
        let raw = self
            .fields
            .get(&FieldId::PhrasePosition)
            .map(|edit| edit.text().trim().to_owned())
            .unwrap_or_default();
        let next = if raw.is_empty() {
            if delta > 0 {
                min.to_string()
            } else {
                String::new()
            }
        } else if let Ok(current) = raw.parse::<i64>() {
            let target = current + i64::from(delta);
            if target < min {
                String::new()
            } else {
                target.min(max).to_string()
            }
        } else if delta > 0 {
            min.to_string()
        } else {
            String::new()
        };
        self.fields
            .insert(FieldId::PhrasePosition, TextEdit::new(next));
        if let Some(editor) = self.phrase.as_mut() {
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
        let phrase = if delete {
            Ok(None)
        } else {
            self.phrase_draft(&editor).map(Some)
        };
        self.refresh_phrases();
        let saved = phrase
            .and_then(|phrase| editor.apply(&self.config.custom_phrases, phrase))
            .and_then(|list| self.write_phrases(&list));
        match saved {
            Ok(()) => self.close_phrase(),
            Err(error) => {
                if let Some(editor) = self.phrase.as_mut() {
                    editor.error = Some(error);
                    editor.confirm_delete = false;
                }
            }
        }
    }

    /// 卡片里填的这一条；权重或候选位置不在范围内时报错。
    fn phrase_draft(&self, editor: &PhraseEditor) -> Result<CustomPhrase, String> {
        let field = |id| {
            self.fields
                .get(&id)
                .map(|edit: &TextEdit| edit.text().to_owned())
                .unwrap_or_default()
        };
        let comment = field(FieldId::PhraseComment);
        let comment = comment.trim();
        Ok(CustomPhrase {
            code: field(FieldId::PhraseCode).trim().to_owned(),
            text: field(FieldId::PhraseText),
            weight: parse_weight(&field(FieldId::PhraseWeight))?,
            enabled: editor.enabled,
            position: parse_position(&field(FieldId::PhrasePosition))?,
            comment: (!comment.is_empty()).then(|| comment.to_owned()),
        })
    }

    /// 选一个导出的短语文件（青简导出的 TSV、TOML，或`文字<Tab>输入码` 的文本），短语并进现有的；同码同文本的不重复加。
    pub(super) fn import_phrases(&mut self) {
        let Some(source) = self
            .file_dialog()
            .set_title(tr("phrases.import_title"))
            .add_filter(tr("phrases.file_filter"), &["tsv", "txt", "toml"])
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
                let (list, added, existing, overflow, limit_reason) =
                    merge_imported_capped(&self.config.custom_phrases, imported);
                if let Some(reason) = limit_reason {
                    skipped.extend(std::iter::repeat_n(reason, overflow));
                }
                if added > 0 {
                    self.write_phrases(&list)?;
                }
                let mut summary = tr_args("phrases.added", &[("n", &added)]);
                if existing > 0 {
                    summary.push_str(&tr_args("phrases.existing", &[("n", &existing)]));
                }
                if let Some(first) = skipped.first() {
                    summary.push_str(&tr_args(
                        "phrases.skipped",
                        &[("n", &skipped.len()), ("first", first)],
                    ));
                }
                Ok(summary)
            });
        self.notice = Some(("phrases-transfer", result.unwrap_or_else(|error| error)));
    }

    /// 全部短语（含关着的）存成一个文件：按扩展名自动选 `.tsv`（推荐，10 万条秒导出）或 `.toml`。
    pub(super) fn export_phrases(&mut self) {
        let phrases = &self.config.custom_phrases;
        if phrases.is_empty() {
            self.notice = Some((
                "phrases-transfer",
                tr("phrases.nothing_to_export").to_owned(),
            ));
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
                &[("n", &phrases.len()), ("path", &target.display())],
            ),
            Err(error) => tr_args("phrases.cant_write", &[("error", &error)]),
        };
        self.notice = Some(("phrases-transfer", notice));
    }

    /// 重读短语文件：设置窗口开着时，候选右键「置顶」可能已经改过它。
    pub(super) fn refresh_phrases(&mut self) {
        if phrases_path(&self.path).exists() {
            self.config.custom_phrases = load_phrases(&self.path);
        }
    }

    pub(super) fn write_phrases(&mut self, list: &[CustomPhrase]) -> Result<(), String> {
        Config::set_custom_phrases(&self.path, list)?;
        self.config.custom_phrases = list.to_vec();
        Ok(())
    }

    /// 导入自定义中文词条释义表（`词条<Tab>释义` UTF-8 TSV），与已有表合并。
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
                self.chinese_gloss_count = total;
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

    /// 清空已导入的中文词条释义表。
    pub(super) fn clear_chinese_gloss(&mut self) {
        let notice = match clear_chinese_glossary(&self.path) {
            Ok(()) => {
                self.chinese_gloss_count = load_chinese_glossary(&self.path).len();
                tr("candidates.chinese_gloss_cleared").to_owned()
            }
            Err(error) => tr_args("phrases.cant_write", &[("error", &error)]),
        };
        self.notice = Some(("chinese-gloss", notice));
    }
}

/// 导入合并时按 `MAX_PHRASES` 截断，避免已有少量短语再导入满额词表时整批被拒。
/// 返回 `(合并后列表, 实际新增数, 已存在跳过数, 超上限跳过数, 上限提示文案)`。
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_and_fuzzy_phrase_search_match_expected_entries() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-phrase-search-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::load(dir.join("config.toml"));
        settings.config.custom_phrases = vec![
            CustomPhrase::new("ui", "界面"),
            CustomPhrase {
                comment: Some("UI 组件库".to_owned()),
                ..CustomPhrase::new("zj", "组件")
            },
            CustomPhrase::new("uib", "前缀命中"),
            CustomPhrase::new("wui", "中间命中"),
            CustomPhrase::new("uibt", "更长命中"),
        ];
        settings
            .fields
            .insert(FieldId::PhraseSearch, TextEdit::new("ui".to_owned()));

        // 精准查找：输入 ui 只出现输入码完全等于 ui 的条目
        settings.phrase_search_mode = PhraseSearchMode::Exact;
        assert_eq!(settings.matching_phrase_indices(), vec![0]);

        // 模糊查找：输入 ui 命中编码、正文或注释包含 ui 的全部条目
        settings.phrase_search_mode = PhraseSearchMode::Fuzzy;
        assert_eq!(settings.matching_phrase_indices(), vec![0, 1, 2, 3, 4]);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stepping_phrase_position_and_weight_respects_bounds_and_empty_default() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-phrase-step-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::load(dir.join("config.toml"));
        settings.open_phrase(None);

        let field = |s: &Settings, id| s.fields.get(&id).unwrap().text().to_owned();
        assert_eq!(field(&settings, FieldId::PhrasePosition), "");
        assert_eq!(field(&settings, FieldId::PhraseWeight), "10");

        // 候选位置：空 -> 1 -> 2 -> ... -> 9（上限封顶），再退回空
        settings.step_phrase_position(-1);
        assert_eq!(field(&settings, FieldId::PhrasePosition), "");
        settings.step_phrase_position(1);
        assert_eq!(field(&settings, FieldId::PhrasePosition), "1");
        settings.step_phrase_position(1);
        assert_eq!(field(&settings, FieldId::PhrasePosition), "2");
        settings.step_phrase_position(-1);
        assert_eq!(field(&settings, FieldId::PhrasePosition), "1");
        settings.step_phrase_position(-1);
        assert_eq!(field(&settings, FieldId::PhrasePosition), "");
        settings
            .fields
            .insert(FieldId::PhrasePosition, TextEdit::new("9"));
        settings.step_phrase_position(1);
        assert_eq!(field(&settings, FieldId::PhrasePosition), "9");

        // 权重：10 -> 11 / 9，下限 1，上限 999
        settings.step_phrase_weight(1);
        assert_eq!(field(&settings, FieldId::PhraseWeight), "11");
        settings.step_phrase_weight(-1);
        assert_eq!(field(&settings, FieldId::PhraseWeight), "10");
        settings
            .fields
            .insert(FieldId::PhraseWeight, TextEdit::new("1"));
        settings.step_phrase_weight(-1);
        assert_eq!(field(&settings, FieldId::PhraseWeight), "1");
        settings
            .fields
            .insert(FieldId::PhraseWeight, TextEdit::new("999"));
        settings.step_phrase_weight(1);
        assert_eq!(field(&settings, FieldId::PhraseWeight), "999");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn merge_imported_capped_truncates_at_max_phrases_without_rejecting_batch() {
        let base = vec![
            CustomPhrase::new("cp", "C盘"),
            CustomPhrase::new("zhengc", "正常"),
        ];
        let mut imported = Vec::with_capacity(MAX_PHRASES);
        imported.push(CustomPhrase::new("cp", "C盘"));
        for i in 0..(MAX_PHRASES - 1) {
            imported.push(CustomPhrase::new("aa", &format!("词{i}")));
        }
        let (list, added, existing, overflow, reason) = merge_imported_capped(&base, imported);
        assert_eq!(list.len(), MAX_PHRASES);
        assert_eq!(existing, 1);
        assert_eq!(added, MAX_PHRASES - 2);
        assert_eq!(overflow, 1);
        assert!(reason.is_some());
        assert!(validate_phrases(&list).is_ok());
    }

    #[test]
    fn saving_keeps_phrases_added_elsewhere_while_the_window_is_open() {
        let dir = std::env::temp_dir().join(format!(
            "qingjian-settings-phrase-stale-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::load(dir.join("config.toml"));
        settings
            .write_phrases(&[CustomPhrase::new("dz", "地址")])
            .unwrap();
        let outside = [
            CustomPhrase::new("dz", "地址"),
            CustomPhrase::new("sj", "时间"),
        ];
        Config::set_custom_phrases(&settings.path, &outside).unwrap();

        settings.open_phrase(None);
        settings
            .fields
            .insert(FieldId::PhraseCode, TextEdit::new("ee"));
        settings
            .fields
            .insert(FieldId::PhraseText, TextEdit::multiline("："));
        settings.save_phrase(false);
        let codes: Vec<String> = load_phrases(&settings.path)
            .into_iter()
            .map(|p| p.code)
            .collect();
        assert_eq!(codes, ["dz", "sj", "ee"]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
