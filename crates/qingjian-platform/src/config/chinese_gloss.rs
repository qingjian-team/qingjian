//! 自定义中文词条释义表持久化：独立存于配置文件同目录的 `chinese-gloss.tsv`。
//!
//! 独立于外语学习译文，导入任意 `词条<Tab>释义` 的 UTF-8 TSV 即可对中文单字或短语显示释义。

use std::path::{Path, PathBuf};

use qingjian_core::ChineseGlossary;

use super::file::{read_existing, write_file};
use crate::i18n::tr;

/// 中文词条释义文件名（与 `config.toml` 同目录）。
pub const CHINESE_GLOSS_FILE: &str = "chinese-gloss.tsv";

/// 根据配置文件路径推算同目录下的中文词条释义表路径。
pub fn chinese_gloss_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(CHINESE_GLOSS_FILE)
}

/// 读取中文词条释义表；文件不存在或读取失败时返回空表。
pub fn load_chinese_glossary(config_path: &Path) -> ChineseGlossary {
    let path = chinese_gloss_path(config_path);
    match std::fs::read_to_string(&path) {
        Ok(source) => {
            let (glossary, skipped) = ChineseGlossary::parse_tsv(&source);
            if skipped > 0 {
                tracing::warn!(
                    path = %path.display(),
                    skipped,
                    "skipped invalid lines while reading chinese-gloss.tsv"
                );
            }
            glossary
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => ChineseGlossary::new(),
        Err(err) => {
            tracing::warn!(path = %path.display(), %err, "failed to read chinese-gloss.tsv");
            ChineseGlossary::new()
        }
    }
}

/// 合并导入一份中文词条释义 TSV，落盘后返回 `(新增或更新条数, 跳过无效行数, 合并后总条数)`。
pub fn import_chinese_glossary(
    config_path: &Path,
    source: &str,
) -> Result<(usize, usize, usize), String> {
    let (incoming, skipped) = ChineseGlossary::parse_tsv(source);
    if incoming.is_empty() {
        return Err(tr("gloss_file.empty").to_owned());
    }
    let path = chinese_gloss_path(config_path);
    let mut current = read_existing(&path)?
        .map(|source| ChineseGlossary::parse_tsv(&source).0)
        .unwrap_or_default();
    let changed = current.merge(incoming);
    write_file(&path, &current.to_tsv()).map_err(|e| e.to_string())?;
    Ok((changed, skipped, current.len()))
}

/// 保存中文词条释义表到同目录 `chinese-gloss.tsv`；表为空时自动清理文件，现有文件读不了时不覆盖。
pub fn save_chinese_glossary(config_path: &Path, glossary: &ChineseGlossary) -> Result<(), String> {
    let path = chinese_gloss_path(config_path);
    read_existing(&path)?;
    if glossary.is_empty() {
        return clear_chinese_glossary(config_path);
    }
    write_file(&path, &glossary.to_tsv()).map_err(|e| e.to_string())
}

/// 清空已导入的中文词条释义表。
pub fn clear_chinese_glossary(config_path: &Path) -> Result<(), String> {
    let path = chinese_gloss_path(config_path);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.to_string()),
    }
}
