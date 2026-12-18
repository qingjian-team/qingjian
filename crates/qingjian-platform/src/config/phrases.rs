//! 自定义短语存储与导入导出：
//! - 独立存放于配置文件同目录下的 `custom-phrases.tsv`（6 列带转义 UTF-8 TSV），支持 10 万条级快速读写，
//!   避免把海量短语塞进 `config.toml` 拖慢普通设置读写与热加载；
//! - `config.toml` 里的 `[[custom_phrases]]`（旧版存的或手写的）读到时并进 `custom-phrases.tsv` 再移走，
//!   保留 `config.toml` 原有注释与其他配置项，写错的条目留在原处供用户排查；
//! - 保存时 `custom-phrases.tsv` 里写错的行原样留着；文件读不了时不保存，免得拿空表盖掉它；
//! - 校验与去重全部单次线性扫描 O(N)，导入认青简 TOML、青简 6 列 TSV 与`文字<Tab>输入码` 的文本。

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use qingjian_core::CustomPhrase;
use qingjian_core::custom_phrase::{
    DEFAULT_WEIGHT, MAX_PHRASES, POSITIONS, WEIGHTS, merge_imported, parse_position,
    validate_phrase, validate_phrases,
};
use serde::Deserialize;
use toml_edit::DocumentMut;

use super::Config;
use super::file::{read_existing, write_file};
use crate::i18n::{tr, tr_args};

/// 独立自定义短语文件名（与 `config.toml` 同目录）。
pub const CUSTOM_PHRASES_FILE: &str = "custom-phrases.tsv";

/// 青简 6 列 TSV 头部标识，用于与「文字\t编码\t权重」的文本自动区分。
const PHRASES_TSV_HEADER: &str = "# qingjian-custom-phrases-v1";

/// 根据配置文件路径推算同目录下的自定义短语文件路径。
pub fn phrases_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name(CUSTOM_PHRASES_FILE)
}

/// 直接从配置文件同目录的 `custom-phrases.tsv` 读取自定义短语（O(N)）。
/// 文件不存在时返回空列表；文件损坏或读失败时记告警并返回空列表。
pub fn load_phrases(config_path: &Path) -> Vec<CustomPhrase> {
    let path = phrases_path(config_path);
    match std::fs::read_to_string(&path) {
        Ok(source) => parse_store_tsv(&source),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(err) => {
            tracing::warn!(path = %path.display(), %err, "failed to read custom-phrases.tsv");
            Vec::new()
        }
    }
}

impl Config {
    /// 保存自定义短语列表到同目录 `custom-phrases.tsv`，校验失败或现有文件读不了时不修改文件；写错的行接在末尾留着。
    /// 若 `config.toml` 中仍有旧版 `[[custom_phrases]]` 合法条目，顺手清理掉（写错的条目原样留存）。
    pub fn set_custom_phrases(
        path: &Path,
        phrases: &[qingjian_core::CustomPhrase],
    ) -> Result<(), String> {
        validate_phrases(phrases)?;
        let store = phrases_path(path);
        let mut content = format_store_tsv(phrases);
        for line in read_existing(&store)?
            .as_deref()
            .map(invalid_store_lines)
            .unwrap_or_default()
        {
            content.push_str(line);
            content.push('\n');
        }
        write_file(&store, &content).map_err(|e| e.to_string())?;
        if let Err(err) = strip_valid_legacy_phrases(path) {
            tracing::warn!(path = %path.display(), %err, "failed to clean legacy custom_phrases from config.toml");
        }
        Ok(())
    }
}

/// 在 `Config::load` 末尾加载独立 `custom-phrases.tsv`；`config.toml` 里带有短语时并进去（同码同文本的不重复加），
/// 写成功后清理 `config.toml` 里的合法条目，写不成就只在这次生效、下次再并。
pub(super) fn load_or_migrate(config_path: &Path, config: &mut Config) {
    let store = phrases_path(config_path);
    let inline = std::mem::take(&mut config.custom_phrases);
    let stored = load_phrases(config_path);
    if inline.is_empty() {
        config.custom_phrases = stored;
        return;
    }
    let (merged, added) = merge_imported(&stored, inline);
    if merged.len() > MAX_PHRASES {
        tracing::warn!(
            max = MAX_PHRASES,
            "custom_phrases in config.toml exceed the limit, not merged"
        );
        config.custom_phrases = stored;
        return;
    }
    match Config::set_custom_phrases(config_path, &merged) {
        Ok(()) => tracing::info!(
            added,
            path = %store.display(),
            "moved custom_phrases from config.toml to custom-phrases.tsv"
        ),
        Err(err) => tracing::warn!(
            path = %store.display(),
            %err,
            "failed to move custom_phrases to custom-phrases.tsv"
        ),
    }
    config.custom_phrases = merged;
}

/// 从 `config.toml` 中移走合法的旧版 `[[custom_phrases]]`，保留原有注释与其他配置；
/// 写错的旧条目继续留在 `config.toml` 中，避免静默丢失用户手写内容。
fn strip_valid_legacy_phrases(config_path: &Path) -> Result<(), String> {
    let source = match std::fs::read_to_string(config_path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.to_string()),
    };
    if !source.contains("custom_phrases") {
        return Ok(());
    }
    let mut document: DocumentMut = source.parse::<DocumentMut>().map_err(|e| e.to_string())?;
    let Some(existing) = document
        .get("custom_phrases")
        .and_then(toml_edit::Item::as_array_of_tables)
        .cloned()
    else {
        return Ok(());
    };
    if existing.is_empty() {
        document.remove("custom_phrases");
        return write_file(config_path, &document.to_string()).map_err(|e| e.to_string());
    }
    let checked = check(existing.iter().map(|table| {
        toml::from_str::<CustomPhrase>(&table.to_string()).map_err(|e| e.message().to_owned())
    }));
    let mut skipped = toml_edit::ArrayOfTables::new();
    for (table, item) in existing.iter().zip(&checked) {
        if item.is_err() {
            skipped.push(table.clone());
        }
    }
    if skipped.is_empty() {
        document.remove("custom_phrases");
    } else {
        document["custom_phrases"] = toml_edit::Item::ArrayOfTables(skipped);
    }
    write_file(config_path, &document.to_string()).map_err(|e| e.to_string())
}

/// O(N) 单次线性校验：读不成短语、字段不合法、超出上限、或与前面条目同码同文本的，返回对应原因（界面语言）。
pub(super) fn check(
    items: impl IntoIterator<Item = Result<CustomPhrase, String>>,
) -> Vec<Result<CustomPhrase, String>> {
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut accepted = 0usize;
    items
        .into_iter()
        .map(|item| {
            let phrase = item?;
            validate_phrase(&phrase)?;
            if accepted >= MAX_PHRASES {
                return Err(tr_args("phrases.limit", &[("max", &MAX_PHRASES)]));
            }
            if !seen.insert((phrase.code.clone(), phrase.text.clone())) {
                return Err(tr_args("phrases.duplicate", &[("code", &phrase.code)]));
            }
            accepted += 1;
            Ok(phrase)
        })
        .collect()
}

/// 读 `config.toml` 里的 `[[custom_phrases]]` 用：写错的条目记一条警告后跳过。
pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<CustomPhrase>, D::Error> {
    let items = Vec::<toml::Value>::deserialize(deserializer)?;
    let checked = check(items.into_iter().map(|item| {
        item.try_into::<CustomPhrase>()
            .map_err(|e| e.message().to_owned())
    }));
    Ok(checked
        .into_iter()
        .enumerate()
        .filter_map(|(index, item)| {
            item.map_err(|reason| {
                tracing::warn!(entry = index + 1, %reason, "invalid custom_phrases entry skipped");
            })
            .ok()
        })
        .collect())
}

/// 将短语列表序列化为独立存储文件 `custom-phrases.tsv`（6 列带转义，支持多行、位置与注释）。
pub fn export_phrases_tsv(phrases: &[CustomPhrase]) -> String {
    format_store_tsv(phrases)
}

fn format_store_tsv(phrases: &[CustomPhrase]) -> String {
    let mut out = String::with_capacity(phrases.len() * 32 + 128);
    out.push_str(PHRASES_TSV_HEADER);
    out.push('\n');
    out.push_str("# code\ttext\tweight\tenabled\tposition\tcomment\n");
    for phrase in phrases {
        out.push_str(&phrase.code);
        out.push('\t');
        push_escaped(&mut out, &phrase.text);
        out.push('\t');
        out.push_str(&phrase.weight.to_string());
        out.push('\t');
        out.push(if phrase.enabled { '1' } else { '0' });
        out.push('\t');
        if let Some(pos) = phrase.position {
            out.push_str(&pos.to_string());
        }
        out.push('\t');
        if let Some(comment) = &phrase.comment {
            push_escaped(&mut out, comment);
        }
        out.push('\n');
    }
    out
}

fn parse_store_tsv(source: &str) -> Vec<CustomPhrase> {
    let (phrases, skipped) = parse_store_tsv_checked(source);
    if !skipped.is_empty() {
        tracing::warn!(
            skipped = skipped.len(),
            first = %skipped[0],
            "skipped invalid lines while reading custom-phrases.tsv"
        );
    }
    phrases
}

fn parse_store_tsv_checked(source: &str) -> (Vec<CustomPhrase>, Vec<String>) {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut items = Vec::new();
    let mut places = Vec::new();
    for (number, raw) in source.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        places.push((
            number + 1,
            line.split('\t')
                .nth(1)
                .map(unescape_field)
                .unwrap_or_default(),
        ));
        items.push(parse_store_line(line));
    }
    let checked = check(items);
    split(checked.into_iter().zip(places).map(|(item, (line, text))| {
        item.map_err(|reason| {
            tr_args(
                "phrase_file.skipped_line",
                &[
                    ("line", &line),
                    ("text", &shortened(&text)),
                    ("reason", &reason),
                ],
            )
        })
    }))
}

/// `custom-phrases.tsv` 的一行。
fn parse_store_line(line: &str) -> Result<CustomPhrase, String> {
    let mut fields = line.split('\t');
    let code = fields.next();
    let text = fields.next();
    let weight = fields.next();
    let enabled = fields.next();
    let position = fields.next();
    let comment = fields.next();
    let preview_text = text.map(unescape_field).unwrap_or_default();
    match (code, text) {
        (Some(code), Some(_)) => {
            let weight = match weight {
                Some(w) if !w.trim().is_empty() => w.trim().parse::<u32>().map_err(|_| {
                    tr_args(
                        "phrases.weight",
                        &[("min", WEIGHTS.start()), ("max", WEIGHTS.end())],
                    )
                }),
                _ => Ok(DEFAULT_WEIGHT),
            };
            let enabled = !matches!(enabled.map(str::trim), Some("0" | "false"));
            let position = match position {
                Some(p) => parse_position(p),
                None => Ok(None),
            };
            let comment = comment
                .map(unescape_field)
                .map(|c| c.trim().to_owned())
                .filter(|c| !c.is_empty());
            weight.and_then(|weight| {
                position.map(|position| CustomPhrase {
                    code: code.trim().to_owned(),
                    text: preview_text,
                    weight,
                    enabled,
                    position,
                    comment,
                })
            })
        }
        _ => Err(tr("phrase_file.no_tab").to_owned()),
    }
}

/// 存储文件里读不成短语的行（字段写错的），保存时原样留着；只是与别的行重复的不算。
fn invalid_store_lines(source: &str) -> Vec<&str> {
    source
        .strip_prefix('\u{feff}')
        .unwrap_or(source)
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter(|line| {
            parse_store_line(line)
                .and_then(|phrase| validate_phrase(&phrase))
                .is_err()
        })
        .collect()
}

fn push_escaped(out: &mut String, text: &str) {
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
}

fn unescape_field(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// 导出的 TOML 文件：只有 `[[custom_phrases]]` 的一份 TOML，能存多行短语、位置与注释；[`import_phrases`] 读回。
pub fn export_phrases(phrases: &[CustomPhrase]) -> String {
    let mut tables = toml_edit::ArrayOfTables::new();
    for phrase in phrases {
        let mut table = toml_edit::Table::new();
        table["code"] = toml_edit::value(phrase.code.as_str());
        table["text"] = toml_edit::value(phrase.text.as_str());
        table["weight"] = toml_edit::value(i64::from(phrase.weight));
        if let Some(pos) = phrase.position {
            table["position"] = toml_edit::value(pos as i64);
        }
        if let Some(comment) = &phrase.comment {
            table["comment"] = toml_edit::value(comment.as_str());
        }
        table["enabled"] = toml_edit::value(phrase.enabled);
        tables.push(table);
    }
    let mut document = toml_edit::DocumentMut::new();
    document["custom_phrases"] = toml_edit::Item::ArrayOfTables(tables);
    format!(
        "# 青简自定义短语，在设置程序「自定义短语」页导入；写法与配置文件里的 [[custom_phrases]] 相同\n\n{document}"
    )
}

/// 读短语文件（青简 6 列 TSV、青简 TOML `[[custom_phrases]]`、`文字<Tab>输入码` 2–5 列文本（Rime `custom_phrase.txt` 的写法），
/// 以及一行多候选 `码: [a, b, c]`）：
/// 返回读得出的短语，与写错跳过的每一条在哪、为什么（按文件顺序，界面语言写的，#857）。
/// 整份配置文件不收：设置与短语各自导入，免得用户以为导了短语、设置也跟着变了。
pub fn import_phrases(source: &str) -> Result<(Vec<CustomPhrase>, Vec<String>), String> {
    // 「UTF-8 带 BOM」存的短语文件：不去掉，第一条短语的文字就带着看不见的 U+FEFF
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let first_line = source
        .lines()
        .next()
        .map(|l| l.trim_end_matches('\r').trim());
    if first_line == Some(PHRASES_TSV_HEADER) {
        let (phrases, skipped) = parse_store_tsv_checked(source);
        if phrases.is_empty() && skipped.is_empty() {
            return Err(tr("phrase_file.unreadable").to_owned());
        }
        return Ok((phrases, skipped));
    }
    // 大型 TSV 文件（如 3 万～10 万行）直接跳过 `toml::Table` 试解析，避免无谓的巨型 TOML 报错开销
    let looks_like_toml = source
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        .is_some_and(|line| line.starts_with('[') || line.contains(" = "));
    if looks_like_toml && let Ok(mut table) = source.parse::<toml::Table>() {
        let items = match table.remove("custom_phrases") {
            Some(toml::Value::Array(items)) => items,
            _ if table.is_empty() => return import_tsv(source),
            _ => return Err(tr("phrase_file.empty").to_owned()),
        };
        if !table.is_empty() {
            return Err(tr("phrase_file.is_config").to_owned());
        }
        let checked = check(items.into_iter().map(|item| {
            item.try_into::<CustomPhrase>()
                .map_err(|e| e.message().to_owned())
        }));
        return Ok(split(checked.into_iter().enumerate().map(
            |(index, item)| {
                item.map_err(|reason| {
                    tr_args(
                        "phrase_file.skipped_entry",
                        &[("entry", &(index + 1)), ("reason", &reason)],
                    )
                })
            },
        )));
    }
    import_tsv(source)
}

/// 读出来的短语与跳过的说明分开。
fn split(
    items: impl Iterator<Item = Result<CustomPhrase, String>>,
) -> (Vec<CustomPhrase>, Vec<String>) {
    let mut phrases = Vec::new();
    let mut skipped = Vec::new();
    for item in items {
        match item {
            Ok(phrase) => phrases.push(phrase),
            Err(reason) => skipped.push(reason),
        }
    }
    (phrases, skipped)
}

/// 「文字、Tab、输入码[、Tab、权重[、Tab、注释或位置[、Tab、注释]]]」一行一条，
/// 亦支持一行多候选写法 `码: [a, b, c]`（按行内顺序生成同权重短语，#1323）；
/// `#` 开头的行与 Rime 文件头（`---` 到 `...`）跳过，权重夹到 [`WEIGHTS`] 里。
/// - 4 列：`文字\t编码\t权重\t注释`（若第 4 列形如 `pos=N` 且 `1..=9`，则解析为候选位置）；
/// - 5 列：`文字\t编码\t权重\t位置(可空或1..9)\t注释`。
fn import_tsv(source: &str) -> Result<(Vec<CustomPhrase>, Vec<String>), String> {
    let mut header = false;
    let mut items = Vec::new();
    // 第几行（从 1 数）与那行的文字，跳过时用来说是哪一条
    let mut places = Vec::new();
    for (number, line) in source.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed == "---" {
            header = true;
            continue;
        }
        if header {
            header = trimmed != "...";
            continue;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !line.contains('\t')
            && let Some((code, values)) = parse_bracket_list_line(trimmed)
        {
            if values.is_empty() {
                places.push((number + 1, trimmed.to_owned()));
                items.push(Err(tr("phrases.empty").to_owned()));
            } else {
                for value in values {
                    places.push((number + 1, value.clone()));
                    items.push(Ok(CustomPhrase::new(&code, &value)));
                }
            }
            continue;
        }
        let mut fields = line.split('\t');
        let (text, code, weight, col4, col5) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        );
        places.push((number + 1, text.unwrap_or_default().to_owned()));
        items.push(match (text, code) {
            (Some(text), Some(code)) => {
                let parsed_weight = weight
                    .and_then(|w| w.trim().parse::<u64>().ok())
                    .map_or(DEFAULT_WEIGHT, |w| {
                        w.clamp(u64::from(*WEIGHTS.start()), u64::from(*WEIGHTS.end())) as u32
                    });
                let (position, comment) = match (col4, col5) {
                    (Some(pos_col), Some(comment_col)) => {
                        let pos = match parse_position(pos_col) {
                            Ok(pos) => pos,
                            Err(err) => {
                                items.push(Err(err));
                                continue;
                            }
                        };
                        let c = comment_col.trim();
                        (pos, (!c.is_empty()).then(|| c.to_owned()))
                    }
                    (Some(extra), None) => {
                        let extra = extra.trim();
                        if let Some(pos_str) = extra.strip_prefix("pos=")
                            && let Ok(pos) = pos_str.trim().parse::<usize>()
                            && POSITIONS.contains(&pos)
                        {
                            (Some(pos), None)
                        } else if !extra.is_empty() {
                            (None, Some(extra.to_owned()))
                        } else {
                            (None, None)
                        }
                    }
                    _ => (None, None),
                };
                Ok(CustomPhrase {
                    weight: parsed_weight,
                    position,
                    comment,
                    ..CustomPhrase::new(code.trim(), text)
                })
            }
            _ => Err(tr("phrase_file.no_tab").to_owned()),
        });
    }
    if items.is_empty() {
        return Err(tr("phrase_file.unreadable").to_owned());
    }
    let checked = check(items);
    Ok(split(checked.into_iter().zip(places).map(
        |(item, (line, text))| {
            item.map_err(|reason| {
                tr_args(
                    "phrase_file.skipped_line",
                    &[
                        ("line", &line),
                        ("text", &shortened(&text)),
                        ("reason", &reason),
                    ],
                )
            })
        },
    )))
}

/// 跳过的说明里引用那行文字：长的只留开头几个字。
fn shortened(text: &str) -> String {
    const SHOWN: usize = 10;
    match text.char_indices().nth(SHOWN) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// 解析一行多候选写法：`码: [a, b, c]`（支持引号包裹含逗号或方括号的项与行尾 `#` 注释）。
/// 不符合 `key: [...]` 结构时返回 `None`，交给常规 TSV 错误提示处理。
fn parse_bracket_list_line(line: &str) -> Option<(String, Vec<String>)> {
    let (raw_key, raw_rhs) = line.split_once(':')?;
    let key = unquote_token(raw_key.trim());
    let inner = raw_rhs.trim().strip_prefix('[')?;
    let mut values = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut was_quoted = false;
    let mut closed = false;
    let mut chars = inner.chars().peekable();
    while let Some(ch) = chars.next() {
        match quote {
            Some('"') => match ch {
                '\\' => match chars.next() {
                    Some('n') => current.push('\n'),
                    Some('r') => current.push('\r'),
                    Some('t') => current.push('\t'),
                    Some('\\') => current.push('\\'),
                    Some('"') => current.push('"'),
                    Some(other) => {
                        current.push('\\');
                        current.push(other);
                    }
                    None => current.push('\\'),
                },
                '"' => quote = None,
                _ => current.push(ch),
            },
            Some('\'') => {
                if ch == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                        current.push('\'');
                    } else {
                        quote = None;
                    }
                } else {
                    current.push(ch);
                }
            }
            Some(_) => unreachable!(),
            None => match ch {
                ',' => {
                    push_bracket_item(&mut values, &mut current, &mut was_quoted);
                }
                // 列表到此为止：后面只剩空白或 `#` 注释的方括号才是结尾，别的是候选内容
                ']' if ends_list(chars.clone()) => {
                    closed = true;
                    break;
                }
                // 引号闭合后到逗号之间的空白不是内容
                _ if was_quoted && ch.is_whitespace() => {}
                '"' | '\'' if !was_quoted && current.trim().is_empty() => {
                    current.clear();
                    quote = Some(ch);
                    was_quoted = true;
                }
                _ => current.push(ch),
            },
        }
    }
    if quote.is_some() || !closed {
        return None;
    }
    push_bracket_item(&mut values, &mut current, &mut was_quoted);
    Some((key, values))
}

fn push_bracket_item(values: &mut Vec<String>, current: &mut String, was_quoted: &mut bool) {
    let item = if *was_quoted {
        std::mem::take(current)
    } else {
        std::mem::take(current).trim().to_owned()
    };
    *was_quoted = false;
    if !item.is_empty() {
        values.push(item);
    }
}

fn unquote_token(token: &str) -> String {
    if token.len() >= 2
        && ((token.starts_with('"') && token.ends_with('"'))
            || (token.starts_with('\'') && token.ends_with('\'')))
    {
        token[1..token.len() - 1].to_owned()
    } else {
        token.to_owned()
    }
}

/// 方括号后面是不是只剩空白或 `#` 注释。
fn ends_list(mut rest: impl Iterator<Item = char>) -> bool {
    rest.find(|c| !c.is_whitespace()).is_none_or(|c| c == '#')
}
