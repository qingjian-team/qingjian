//! 屏蔽词的存储与导入导出：独立存于配置同目录的 `blocked-words.tsv`，每行两列：词与匹配方式，Tab 分开。
//!
//! `config.toml` 里的 `[dictionaries] blocked`（旧版存的或手写的）读到时并进来再移走，都按「含有就挡」；
//! 文件读不了时不保存，免得拿空表盖掉它。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use qingjian_core::BlockedWord;
use toml_edit::{DocumentMut, Item};

use super::Config;
use super::file::{read_existing, write_file};

/// 独立屏蔽词文件名（与 `config.toml` 同目录）。
pub const BLOCKED_WORDS_FILE: &str = "blocked-words.tsv";

const HEADER: &str = "# qingjian-blocked-v1\n# word\tmatch\n";

/// 第二列：只挡这个词。别的写法与没有这一列的都按「含有就挡」。
const EXACT: &str = "exact";

const CONTAINS: &str = "contains";

pub fn blocked_words_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(BLOCKED_WORDS_FILE)
}

/// 读配置同目录的 `blocked-words.tsv`。没有这个文件是空表；读不了记告警、也给空表。
pub fn load_blocked_words(config_path: &Path) -> Vec<BlockedWord> {
    let path = blocked_words_path(config_path);
    match std::fs::read_to_string(&path) {
        Ok(source) => parse_blocked_words(&source),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "failed to read blocked-words.tsv");
            Vec::new()
        }
    }
}

/// 解析 `.tsv`，也认一行一个词的 `.txt`：跳过空行与 `#` 开头的行，同一个词只留第一条。
pub fn parse_blocked_words(source: &str) -> Vec<BlockedWord> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut seen = HashSet::new();
    source
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let text = fields.next()?;
            // 词本身以 # 开头时写成 `\#`，不和注释行混
            let text = match text.strip_prefix('\\') {
                Some(rest) if rest.starts_with('#') => rest,
                _ => text,
            };
            if fields.next().map(str::trim) == Some(EXACT) {
                BlockedWord::exact(text)
            } else {
                BlockedWord::containing(text)
            }
        })
        .filter(|word| seen.insert(word.text.clone()))
        .collect()
}

/// 存储文件与导出文件的内容，[`parse_blocked_words`] 读回。
pub fn format_blocked_words(words: &[BlockedWord]) -> String {
    let mut out = String::from(HEADER);
    for word in words {
        if word.text.starts_with('#') {
            out.push('\\');
        }
        // 一行一条、Tab 分列，词里的换行与 Tab 换成空格
        out.extend(
            word.text
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c }),
        );
        out.push('\t');
        out.push_str(if word.exact { EXACT } else { CONTAINS });
        out.push('\n');
    }
    out
}

impl Config {
    /// 整份写回 `blocked-words.tsv`；现有文件读不了时不写，返回原因。
    pub fn set_blocked_words(path: &Path, words: &[BlockedWord]) -> Result<(), String> {
        let store = blocked_words_path(path);
        read_existing(&store)?;
        write_file(&store, &format_blocked_words(words)).map_err(|error| error.to_string())
    }
}

/// 在 `Config::load` 末尾装上屏蔽词；`config.toml` 里还写着的并进去（已有的词不重复加）再移走，
/// 写不成就只在这次生效、下次再并。
pub(super) fn load_or_migrate(config_path: &Path, config: &mut Config) {
    let inline = std::mem::take(&mut config.dictionaries.blocked);
    let mut words = load_blocked_words(config_path);
    if !inline.is_empty() {
        let mut known: HashSet<String> = words.iter().map(|word| word.text.clone()).collect();
        words.extend(
            inline
                .iter()
                .filter_map(|text| BlockedWord::containing(text))
                .filter(|word| known.insert(word.text.clone())),
        );
        match Config::set_blocked_words(config_path, &words)
            .and_then(|()| strip_inline(config_path))
        {
            Ok(()) => tracing::info!("moved blocked words from config.toml to blocked-words.tsv"),
            Err(error) => {
                tracing::warn!(%error, "failed to move blocked words to blocked-words.tsv");
            }
        }
    }
    config.blocked_words = words;
}

/// 从 `config.toml` 移走 `[dictionaries] blocked`，其余内容与注释原样保留。
fn strip_inline(config_path: &Path) -> Result<(), String> {
    let Some(source) = read_existing(config_path)? else {
        return Ok(());
    };
    let mut document: DocumentMut = source
        .parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())?;
    let removed = document
        .get_mut("dictionaries")
        .and_then(Item::as_table_like_mut)
        .and_then(|table| table.remove("blocked"));
    if removed.is_none() {
        return Ok(());
    }
    write_file(config_path, &document.to_string()).map_err(|error| error.to_string())
}
