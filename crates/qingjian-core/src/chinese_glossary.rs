//! 中文词条释义表：按简体单字或词条查中文注释（如 `恰纳加菜` → `〔~ 土耳其的一个地方，特洛伊遗址所在地〕`）。
//!
//! 独立于外语学习译文（[`crate::Translation`]）：即使关闭外语译文也会展示，开启外语译文时两者并存。
//! 文件格式为 UTF-8 TSV：`词条<Tab>释义`，支持 `#` 注释行、空行与 UTF-8 BOM。

use std::collections::HashMap;

/// 内存中的中文词条释义索引（`词条 -> 释义`），按词条 O(1) 查询。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChineseGlossary {
    entries: HashMap<String, String>,
}

impl ChineseGlossary {
    /// 空释义表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 词条数。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 查一条中文词条的释义。
    pub fn get(&self, word: &str) -> Option<&str> {
        self.entries.get(word).map(String::as_str)
    }

    /// 插入或覆盖一条释义；词条或释义去掉首尾空白后为空时忽略。
    pub fn insert(&mut self, word: impl Into<String>, gloss: impl Into<String>) {
        let word = word.into();
        let word = word.trim();
        let gloss = gloss.into();
        let gloss = gloss.trim();
        if word.is_empty() || gloss.is_empty() {
            return;
        }
        self.entries.insert(word.to_owned(), gloss.to_owned());
    }

    /// 删除一条词条释义，存在且已删时返回 `true`。
    pub fn remove(&mut self, word: &str) -> bool {
        self.entries.remove(word.trim()).is_some()
    }

    /// 按词条字典序返回全部 `(词条, 释义)`，供设置页分页展示与检索。
    pub fn sorted_entries(&self) -> Vec<(String, String)> {
        let mut pairs: Vec<(String, String)> = self
            .entries
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        pairs.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        pairs
    }

    /// 解析 UTF-8 TSV（`词条<Tab>释义`）：返回解析出的释义表与跳过的无效行数。
    /// 同一词条在文件里多次出现时保留后者（后写覆盖前写，方便追加修订）。
    pub fn parse_tsv(source: &str) -> (Self, usize) {
        let source = source.strip_prefix('\u{feff}').unwrap_or(source);
        let mut glossary = Self::new();
        let mut skipped = 0;
        let mut header = false;
        for raw in source.lines() {
            let line = raw.trim_end_matches('\r');
            if line == "---" {
                header = true;
                continue;
            }
            if header {
                header = line != "...";
                continue;
            }
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((word, gloss)) = line.split_once('\t') else {
                skipped += 1;
                continue;
            };
            let word = word.trim();
            let gloss = gloss.trim();
            if word.is_empty() || gloss.is_empty() {
                skipped += 1;
                continue;
            }
            glossary
                .entries
                .insert(word.to_owned(), unescape_field(gloss));
        }
        (glossary, skipped)
    }

    /// 合并另一份释义表（同词条以后者覆盖），返回本次新增或更新的条数。
    pub fn merge(&mut self, other: Self) -> usize {
        let mut changed = 0;
        for (word, gloss) in other.entries {
            match self.entries.get(&word) {
                Some(existing) if existing == &gloss => {}
                _ => {
                    self.entries.insert(word, gloss);
                    changed += 1;
                }
            }
        }
        changed
    }

    /// 按词条字典序序列化为 UTF-8 TSV，供持久化与编辑。
    pub fn to_tsv(&self) -> String {
        let mut pairs: Vec<(&str, &str)> = self
            .entries
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        pairs.sort_unstable_by_key(|(k, _)| *k);
        let mut out = String::with_capacity(pairs.len() * 32 + 64);
        out.push_str("# 青简中文词条释义表（词条<Tab>释义）\n");
        for (word, gloss) in pairs {
            out.push_str(word);
            out.push('\t');
            out.push_str(&escape_field(gloss));
            out.push('\n');
        }
        out
    }
}

fn escape_field(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(ch),
        }
    }
    out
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_merge_and_round_trip_tsv() {
        let src = "\u{feff}# 注释行\n\n恰纳加菜\t〔~ 土耳其的一个地方，特洛伊遗址所在地〕\n敲\t从高处向下打\n无效行\n";
        let (mut glossary, skipped) = ChineseGlossary::parse_tsv(src);
        assert_eq!(skipped, 1);
        assert_eq!(glossary.len(), 2);
        assert_eq!(
            glossary.get("恰纳加菜"),
            Some("〔~ 土耳其的一个地方，特洛伊遗址所在地〕")
        );
        assert_eq!(glossary.get("敲"), Some("从高处向下打"));

        let (extra, _) = ChineseGlossary::parse_tsv("敲\t叩击\n青简\t中文输入法\n");
        assert_eq!(glossary.merge(extra), 2);
        assert_eq!(glossary.get("敲"), Some("叩击"));
        assert_eq!(glossary.get("青简"), Some("中文输入法"));

        let dumped = glossary.to_tsv();
        let (reloaded, skipped2) = ChineseGlossary::parse_tsv(&dumped);
        assert_eq!(skipped2, 0);
        assert_eq!(reloaded, glossary);

        assert_eq!(
            glossary.sorted_entries(),
            vec![
                (
                    "恰纳加菜".to_owned(),
                    "〔~ 土耳其的一个地方，特洛伊遗址所在地〕".to_owned()
                ),
                ("敲".to_owned(), "叩击".to_owned()),
                ("青简".to_owned(), "中文输入法".to_owned()),
            ]
        );
        assert!(glossary.remove("敲"));
        assert!(!glossary.remove("不存在"));
        assert_eq!(glossary.len(), 2);
    }
}
