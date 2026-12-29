//! 找到的一套形码方案：还没读码表，只有名字、码表路径与规则。

use std::path::PathBuf;

use qingjian_core::CodeScheme;
use qingjian_dictionary::{CodeTable, DictionaryError};

use super::WUBI86;
use crate::{CodeRules, SchemeMeta};

/// 一套可用的形码方案。列表与设置页只要它；真要用时 [`Self::load`] 才读码表。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeSchemeEntry {
    /// 配置里 `[general] code` 写的值，也是用户目录下的目录名。
    pub id: String,

    /// 界面与状态条展示的名称。
    pub label: String,

    /// 方案元信息。
    pub meta: SchemeMeta,

    /// 码表文件路径（TSV 或 `.qj`）。
    pub table: PathBuf,

    /// 用户导入的、给这套方案的形码词库（见 [`super::list_words`]），载入时并进码表。
    pub words: Vec<PathBuf>,

    /// 满码唯一时自动上屏。
    pub auto_commit: bool,

    /// 顶字。
    pub top: bool,

    /// 混输时满码唯一自动上屏，用户显式开启才生效。
    pub mixed_auto_commit: bool,

    /// 混输时优先形码候选，并将满码后的字母作为下一词首码。
    pub mixed_top: bool,

    /// 候选旁显示形码编码（方便学习或反查五笔编码）。
    pub show_code: bool,

    /// 纯形码满码空码后再敲字母自动清空错码重起。
    pub clear_on_empty: bool,

    /// `scheme.toml` 写了满码长度就是它，没写为 `None`（读码表时按最常见的编码长度算）。
    pub code_length: Option<usize>,

    /// 连续组词的取码规则；`wubi86` 启用 86 五笔规则，空串不生成词码。
    pub phrase_rule: String,

    /// 是不是随包的那套（设置页不给删）。用户目录里的同名方案盖过它时为 `false`。
    pub bundled: bool,
}

impl CodeSchemeEntry {
    /// 用户在设置里改过的规则盖上去（见 [`CodeRules`]）。
    pub fn with_rules(mut self, rules: CodeRules) -> Self {
        self.auto_commit = rules.auto_commit.unwrap_or(self.auto_commit);
        self.top = rules.top.unwrap_or(self.top);
        self.mixed_auto_commit = rules.mixed_auto_commit.unwrap_or(self.mixed_auto_commit);
        self.mixed_top = rules.mixed_top.unwrap_or(self.mixed_top);
        self.show_code = rules.show_code.unwrap_or(self.show_code);
        self.clear_on_empty = rules.clear_on_empty.unwrap_or(self.clear_on_empty);
        self
    }

    /// 读码表并上用户的形码词库，装成 Core 的方案。词库坏了只记日志、跳过：一本词库不能拖垮整套方案。
    pub fn load(&self) -> Result<CodeScheme, DictionaryError> {
        let mut table = CodeTable::from_path(&self.table)?;
        for path in &self.words {
            match CodeTable::from_path(path) {
                Ok(words) => table.merge(words),
                Err(error) => {
                    tracing::warn!(file = %path.display(), %error, "failed to read code words dictionary, skipped");
                }
            }
        }
        let mut scheme = CodeScheme::new(self.log_key(), table);
        scheme.auto_commit = self.auto_commit;
        scheme.top = self.top;
        scheme.mixed_auto_commit = self.mixed_auto_commit;
        scheme.mixed_top = self.mixed_top;
        scheme.show_code = self.show_code;
        scheme.clear_on_empty = self.clear_on_empty;
        scheme.wubi_phrases = self.phrase_rule == WUBI86;
        if let Some(length) = self.code_length.filter(|length| *length > 0) {
            scheme.code_length = length;
        }
        Ok(scheme)
    }

    /// 输入日志里的方案键：86 五笔沿用老日志的 `wubi`，其余就是方案 id。
    pub fn log_key(&self) -> String {
        if self.id == WUBI86 {
            "wubi".to_owned()
        } else {
            self.id.clone()
        }
    }
}
