//! 形码码表：按编码查字词（五笔）。
//!
//! 与 [`crate::Dictionary`] 的区别在键：词库按拼音音节序列查，码表按编码本身查，
//! 敲的编码是词的编码的前缀即可命中（`gan` 命中编码 `gant` 的 开发），没有音节也没有切分。
//!
//! 文件格式 TSV：
//!
//! ```text
//! 词\t编码\t词频
//! 开发\tgant\t9000
//! ```
//!
//! `#` 开头为注释行，空行忽略。编码统一按小写存，查询输入也须已小写；编码里有字母以外的字符的行跳过。
//!
//! 随包方案的码表打成 `.qj`（`Kind::CodeTable`，`dict-convert pack codetable`）：方案的名字、作者、许可、版本、简介写在元数据里，
//! `TEXT` 一节是按原行序写回的 TSV，打开时照旧解析。

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use qingjian_format::{Container, Kind, Metadata, Writer};

use crate::error::DictionaryError;
use crate::matching::Match;
use crate::tones::Tones;

/// `.qj` 里放 TSV 原文的那一节。
const TEXT_TAG: [u8; 4] = *b"TEXT";

/// 一条码表词目。
#[derive(Debug, Clone)]
struct Entry {
    /// 全码，小写。
    code: String,

    /// 码表中的行序；单码精确命中按此顺序选候选。
    order: usize,

    /// 词。
    text: String,

    /// 静态词频。
    frequency: u32,
}

/// 形码码表。词目按 `(编码, 词频降序)` 排好，同前缀的是一段连续区间。
///
/// `Clone` 是给回放用的：`Engine::set_code_table` 收所有权，而回放要在方案之间来回切，
/// 手里得留一份（整份日志通常只有一套方案，切的次数很少）。
#[derive(Debug, Default, Clone)]
pub struct CodeTable {
    /// 按编码字节序升序，同一个编码下按词频降序。
    entries: Vec<Entry>,

    /// 按词文本排序的条目下标，供上屏后的词语补全查询。
    text_index: Vec<usize>,

    /// 全部词频之和，上下文得分的兜底用。
    total_frequency: u64,

    /// 满码有几个字母（五笔是 4）：码表里最常见的编码长度。全码占绝大多数，取最常见的而不是最长的，
    /// 个别写错的长编码（极点码表里 `TF卡` 是 `ttfhh`）不至于把满码拖成 5。
    full_code_len: usize,

    /// 新合并码表的行序起点。
    next_order: usize,
    full_codes: BTreeMap<char, String>,
}

impl CodeTable {
    pub fn parse(source: &str) -> Result<Self, DictionaryError> {
        let mut entries: Vec<Entry> = Vec::new();
        let mut untypable = 0usize;
        for (index, raw) in source.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let number = index + 1;
            let mut fields = line.split('\t');
            let text = fields
                .next()
                .filter(|s| !s.is_empty())
                .ok_or(DictionaryError::Line {
                    line: number,
                    reason: "missing word",
                })?;
            let code = fields
                .next()
                .filter(|s| !s.is_empty())
                .ok_or(DictionaryError::Line {
                    line: number,
                    reason: "missing code",
                })?;
            let frequency = fields
                .next()
                .map(|s| s.trim().parse::<u32>())
                .transpose()
                .map_err(|_| DictionaryError::Line {
                    line: number,
                    reason: "frequency is not a non-negative integer",
                })?
                .unwrap_or(1);
            // 编码只能是字母：别的键（`;` `,`）进不了形码查询，这种行收了也打不出来
            if !code.chars().all(|c| c.is_ascii_alphabetic()) {
                untypable += 1;
                continue;
            }
            entries.push(Entry {
                code: code.to_ascii_lowercase(),
                order: index,
                text: text.to_owned(),
                frequency,
            });
        }
        sort_and_dedup(&mut entries);
        let total_frequency = entries.iter().map(|e| u64::from(e.frequency)).sum();
        let full_code_len = most_common_len(&entries);
        let next_order = entries
            .iter()
            .map(|entry| entry.order)
            .max()
            .map_or(0, |order| order + 1);
        if untypable > 0 {
            tracing::warn!(untypable, "code table rows with non-letter codes skipped");
        }
        tracing::debug!(entries = entries.len(), full_code_len, "code table loaded");
        Ok(Self {
            full_codes: full_codes(&entries),
            text_index: text_index(&entries),
            entries,
            total_frequency,
            full_code_len,
            next_order,
        })
    }

    /// 按文件内容选加载方式：`.qj` 取出 `TEXT` 一节解析，否则当 TSV 读。
    pub fn from_path(path: impl AsRef<Path>) -> Result<Self, DictionaryError> {
        let path = path.as_ref();
        if Container::is_qj(path) {
            Self::parse(&Container::open(path, Kind::CodeTable)?.text(TEXT_TAG)?)
        } else {
            Self::parse(&std::fs::read_to_string(path)?)
        }
    }

    /// 写成 `.qj`：词目按码表原来的行序写回 TSV（单码按行序出候选，顺序不能丢）。`metadata.entries` 会填成词目数。
    pub fn write_qj(&self, path: &Path, metadata: &Metadata) -> Result<(), DictionaryError> {
        let mut rows: Vec<&Entry> = self.entries.iter().collect();
        rows.sort_by_key(|entry| entry.order);
        let mut text = String::new();
        for entry in rows {
            let _ = writeln!(text, "{}\t{}\t{}", entry.text, entry.code, entry.frequency);
        }
        let metadata = Metadata {
            entries: self.entries.len() as u64,
            ..metadata.clone()
        };
        Writer::new(Kind::CodeTable, &metadata)?
            .section(TEXT_TAG, text.as_bytes())
            .write_to(path)?;
        Ok(())
    }

    /// 把用户的形码词库并进来。满码长度仍按原表算：几条自造词不该改掉方案的码长。
    pub fn merge(&mut self, other: CodeTable) {
        if self.entries.is_empty() {
            self.full_code_len = other.full_code_len;
        }
        let order_offset = self.next_order;
        self.entries
            .extend(other.entries.into_iter().map(|mut entry| {
                entry.order += order_offset;
                entry
            }));
        self.next_order += other.next_order;
        sort_and_dedup(&mut self.entries);
        self.total_frequency = self.entries.iter().map(|e| u64::from(e.frequency)).sum();
        self.full_codes = full_codes(&self.entries);
        self.text_index = text_index(&self.entries);
    }

    /// 单字最长编码；同长时按码表排序取第一条，不用用户敲入的简码取词码。
    pub fn full_code(&self, character: char) -> Option<&str> {
        self.full_codes.get(&character).map(String::as_str)
    }

    /// 插入新组词，不重排整张表或改变单字简码顺序；相同词码已存在时不重复插入。
    pub fn insert_phrase(&mut self, text: &str, code: &str, frequency: u32) -> bool {
        if !(2..=10).contains(&text.chars().count())
            || code.is_empty()
            || !code.chars().all(|character| character.is_ascii_lowercase())
        {
            return false;
        }
        let start = self
            .entries
            .partition_point(|entry| entry.code.as_str() < code);
        let end = self
            .entries
            .partition_point(|entry| entry.code.as_str() <= code);
        if self.entries[start..end]
            .iter()
            .any(|entry| entry.text == text)
        {
            return false;
        }
        let offset = self.entries[start..end].partition_point(|entry| {
            entry.frequency > frequency
                || (entry.frequency == frequency && entry.text.as_str() < text)
        });
        let inserted = start + offset;
        self.entries.insert(
            inserted,
            Entry {
                code: code.to_owned(),
                order: self.next_order,
                text: text.to_owned(),
                frequency,
            },
        );
        self.next_order += 1;
        self.total_frequency += u64::from(frequency);
        for index in &mut self.text_index {
            if *index >= inserted {
                *index += 1;
            }
        }
        let position = self.text_index.partition_point(|&index| {
            compare_text_entries(&self.entries[index], &self.entries[inserted]).is_lt()
        });
        self.text_index.insert(position, inserted);
        true
    }

    /// 查询以文本开头的完整词，按词频降序返回。
    pub fn complete_text(&self, prefix: &str, limit: usize) -> Vec<Match<'_>> {
        if prefix.is_empty() || limit == 0 {
            return Vec::new();
        }
        let start = self
            .text_index
            .partition_point(|&index| self.entries[index].text.as_str() < prefix);
        let mut hits: Vec<&Entry> = self.text_index[start..]
            .iter()
            .map(|&index| &self.entries[index])
            .take_while(|entry| entry.text.starts_with(prefix))
            .filter(|entry| entry.text != prefix)
            .collect();
        // 同一个词的最合适编码已在建索引时排到最前。
        hits.dedup_by(|a, b| a.text == b.text);
        let order = |a: &&Entry, b: &&Entry| {
            b.frequency
                .cmp(&a.frequency)
                .then_with(|| a.text.cmp(&b.text))
                .then_with(|| a.code.cmp(&b.code))
        };
        if hits.len() > limit {
            hits.select_nth_unstable_by(limit, order);
        }
        hits.truncate(limit);
        hits.sort_by(order);
        hits.into_iter()
            .map(|entry| Match {
                text: &entry.text,
                pinyin: &entry.code,
                frequency: entry.frequency,
                reading_total: 0,
                tones: Tones::default(),
                secondary: false,
                exact: false,
            })
            .collect()
    }

    /// 编码正好等于输入，或输入是它的前缀的词，最多 `limit` 条。
    ///
    /// 编码与输入相等（这个词打全了）的排在最前；单字母精确码按码表行序，其余按词频降序。
    /// `limit` 之后的不返回。
    /// 单字母输入（`g`，一级简码）的前缀区间有上万条，所以先按 `limit` 线性选出前面一段再排序，
    /// 不是把整个区间排完再截断——`lookup` 在每次按键的路径上。
    pub fn lookup(&self, code: &str, limit: usize) -> Vec<Match<'_>> {
        if code.is_empty() || limit == 0 {
            return Vec::new();
        }
        let order = |a: &&Entry, b: &&Entry| {
            (b.code == code)
                .cmp(&(a.code == code))
                .then_with(|| {
                    if code.len() == 1 && a.code == code && b.code == code {
                        a.order.cmp(&b.order)
                    } else {
                        b.frequency.cmp(&a.frequency)
                    }
                })
                .then_with(|| a.code.cmp(&b.code))
                .then_with(|| a.text.cmp(&b.text))
        };
        let start = self.entries.partition_point(|e| e.code.as_str() < code);
        let mut hits: Vec<&Entry> = self.entries[start..]
            .iter()
            .take_while(|e| e.code.starts_with(code))
            .collect();
        if hits.len() > limit {
            hits.select_nth_unstable_by(limit, order);
            hits.truncate(limit);
        }
        hits.sort_by(order);
        hits.into_iter()
            .map(|entry| Match {
                text: entry.text.as_str(),
                pinyin: entry.code.as_str(),
                frequency: entry.frequency,
                reading_total: 0,
                tones: Tones::default(),
                secondary: false,
                exact: entry.code == code,
            })
            .collect()
    }

    /// 全部词频之和。
    pub fn total_frequency(&self) -> u64 {
        self.total_frequency
    }

    /// 满码的字母数（最常见的编码长度）；空表为 0。
    pub fn full_code_len(&self) -> usize {
        self.full_code_len
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn text_index(entries: &[Entry]) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..entries.len()).collect();
    indices.sort_unstable_by(|&a, &b| compare_text_entries(&entries[a], &entries[b]));
    indices
}

fn compare_text_entries(a: &Entry, b: &Entry) -> std::cmp::Ordering {
    a.text
        .cmp(&b.text)
        .then_with(|| b.code.len().cmp(&a.code.len()))
        .then_with(|| b.frequency.cmp(&a.frequency))
        .then_with(|| a.code.cmp(&b.code))
}

fn full_codes(entries: &[Entry]) -> BTreeMap<char, String> {
    let mut codes: BTreeMap<char, String> = BTreeMap::new();
    for entry in entries {
        let mut chars = entry.text.chars();
        if let Some(character) = chars.next()
            && chars.next().is_none()
            && codes
                .get(&character)
                .is_none_or(|code| code.len() < entry.code.len())
        {
            codes.insert(character, entry.code.clone());
        }
    }
    codes
}

/// 按 `(编码, 词频降序)` 排好；同一个词记了两遍（不同码表版本合并、自造词与原表重了）留词频高的那条，排完序就是靠前的那条。
fn sort_and_dedup(entries: &mut Vec<Entry>) {
    entries.sort_by(|a, b| {
        a.code
            .cmp(&b.code)
            .then_with(|| b.frequency.cmp(&a.frequency))
            .then_with(|| a.text.cmp(&b.text))
    });
    entries.dedup_by(|a, b| a.code == b.code && a.text == b.text);
}

/// 最常见的编码长度，一样多时取长的。
fn most_common_len(entries: &[Entry]) -> usize {
    let mut counts: Vec<usize> = Vec::new();
    for entry in entries {
        let len = entry.code.len();
        if counts.len() <= len {
            counts.resize(len + 1, 0);
        }
        counts[len] += 1;
    }
    counts
        .iter()
        .enumerate()
        .max_by_key(|&(len, count)| (*count, len))
        .map_or(0, |(len, _)| len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_completions_survive_insert_and_merge() {
        let mut table = CodeTable::parse(
            "中国\tkhlg\t30\n中国人\tklw\t100\n中国人\tklww\t20\n中国话\tklyt\t50\n",
        )
        .unwrap();
        let hits = table.complete_text("中国", 3);
        assert_eq!(
            hits.iter()
                .map(|hit| (hit.text, hit.pinyin))
                .collect::<Vec<_>>(),
            [("中国话", "klyt"), ("中国人", "klww")]
        );
        assert!(table.insert_phrase("中国队", "klbw", 80));
        table.merge(CodeTable::parse("中国画\tklgl\t70\n").unwrap());
        let hits = table.complete_text("中国", 2);
        assert_eq!(
            hits.iter().map(|hit| hit.text).collect::<Vec<_>>(),
            ["中国队", "中国画"]
        );
        assert!(table.complete_text("", 5).is_empty());
        assert!(table.complete_text("中国", 0).is_empty());
    }

    #[test]
    fn text_completions_keep_index_valid_when_codes_are_inserted_before_existing_rows() {
        let mut table = CodeTable::parse(
            "中国人\tklw\t100\n中国人\tklww\t10\n中国话\tklyt\t30\n开发者\tgnft\t10\n",
        )
        .unwrap();
        assert!(table.insert_phrase("中国人", "aaaa", 40));
        assert!(table.insert_phrase("中国队", "aaab", 25));
        assert!(table.insert_phrase("中国画", "zzzz", 20));
        assert_eq!(
            table
                .complete_text("中国", 3)
                .iter()
                .map(|hit| (hit.text, hit.pinyin))
                .collect::<Vec<_>>(),
            [("中国人", "aaaa"), ("中国话", "klyt"), ("中国队", "aaab")]
        );
        assert!(table.complete_text("中国人", 5).is_empty());
    }

    #[test]
    fn inserts_phrases_without_changing_shortcut_order_or_duplicates() {
        let mut table = CodeTable::parse("甲\ta\t1\n乙\ta\t100\n甲\tabcd\t10\n").unwrap();
        assert!(table.insert_phrase("甲乙", "abef", 100));
        assert!(!table.insert_phrase("甲乙", "abef", 100));
        assert!(!table.insert_phrase("甲", "x", 100));
        assert_eq!(
            table
                .lookup("a", 3)
                .iter()
                .map(|hit| hit.text)
                .collect::<Vec<_>>(),
            ["甲", "乙", "甲乙"]
        );
        assert_eq!(table.full_code('甲'), Some("abcd"));
        assert_eq!(table.total_frequency(), 211);
    }

    #[test]
    fn looks_up_by_prefix_and_prefers_the_exact_code() {
        let table =
            CodeTable::parse("开发\tgant\t900\n开\tga\t5000\n一\tggll\t100000\n个\twhj\t8000\n")
                .unwrap();
        // 打全了的编码排在前缀命中的词前面，哪怕前缀词词频更高
        let hits = table.lookup("ga", 10);
        assert_eq!(
            hits.iter().map(|h| (h.text, h.exact)).collect::<Vec<_>>(),
            [("开", true), ("开发", false)]
        );
        // 没打全的编码只按词频
        let hits = table.lookup("g", 10);
        assert_eq!(
            hits.iter().map(|h| h.text).collect::<Vec<_>>(),
            ["一", "开", "开发"]
        );
        assert!(hits.iter().all(|h| !h.exact));
        assert!(table.lookup("zzz", 10).is_empty());
        assert!(table.lookup("", 10).is_empty());
        assert!(table.lookup("ga", 0).is_empty());
    }

    #[test]
    fn truncates_to_the_limit_keeping_the_best() {
        // 命中条数多于 limit 时先线性选一段再排，结果要与整体排序的前几条一致
        let table =
            CodeTable::parse("甲\tgaa\t10\n乙\tgab\t50\n丙\tgac\t30\n丁\tgad\t40\n戊\tgae\t20\n")
                .unwrap();
        assert_eq!(
            table
                .lookup("ga", 3)
                .iter()
                .map(|h| h.text)
                .collect::<Vec<_>>(),
            ["乙", "丁", "丙"]
        );
        assert_eq!(table.lookup("ga", 9).len(), 5);
        assert_eq!(table.lookup("ga", 5).len(), 5);
    }

    #[test]
    fn single_letter_codes_follow_table_order_before_frequency() {
        let table =
            CodeTable::parse("首选\tg\t1\n次选\tg\t999999\n前缀词\tga\t1000000\n第三\tg\t10\n")
                .unwrap();
        assert_eq!(
            table
                .lookup("g", 2)
                .iter()
                .map(|hit| hit.text)
                .collect::<Vec<_>>(),
            ["首选", "次选"]
        );
        assert_eq!(
            table
                .lookup("g", 10)
                .iter()
                .map(|hit| hit.text)
                .collect::<Vec<_>>(),
            ["首选", "次选", "第三", "前缀词"]
        );
    }

    #[test]
    fn keeps_the_highest_frequency_of_a_duplicated_entry() {
        let table = CodeTable::parse("开发\tgant\t900\n开发\tgant\t3000\n").unwrap();
        assert_eq!(table.len(), 1);
        assert_eq!(table.lookup("gant", 10)[0].frequency, 3000);
    }

    #[test]
    fn merges_user_words_into_the_table() {
        let mut table = CodeTable::parse("一\tggll\t100000\n开发\tgant\t900\n").unwrap();
        table.merge(CodeTable::parse("青简\tgetu\t1\n开发\tgant\t5\n小青\tihge\t1\n").unwrap());
        assert_eq!(table.len(), 4);
        assert_eq!(table.lookup("getu", 10)[0].text, "青简");
        assert_eq!(table.lookup("gant", 10)[0].frequency, 900);
        assert_eq!(table.total_frequency(), 100000 + 900 + 1 + 1);
        assert_eq!(table.full_code_len(), 4);
    }

    #[test]
    fn merged_single_letter_codes_follow_the_combined_table_order() {
        let mut table = CodeTable::parse("主表\tg\t1\n").unwrap();
        table.merge(CodeTable::parse("追加\tg\t999999\n").unwrap());
        assert_eq!(
            table
                .lookup("g", 10)
                .iter()
                .map(|hit| hit.text)
                .collect::<Vec<_>>(),
            ["主表", "追加"]
        );
    }

    #[test]
    fn rejects_lines_without_a_code() {
        assert!(CodeTable::parse("开发\n").is_err());
        assert!(CodeTable::parse("开发\tgant\t不是数字\n").is_err());
    }

    #[test]
    fn skips_codes_that_are_not_letters() {
        let table = CodeTable::parse("开\tga\t5000\n逗\tg;\t10\n").unwrap();
        assert_eq!(table.len(), 1);
    }

    #[test]
    fn the_full_code_is_the_most_common_length_not_the_longest() {
        let table =
            CodeTable::parse("开\tga\t5000\n一\tggll\t100000\n中国\tkhlg\t9000\nTF卡\tttfhh\t1\n")
                .unwrap();
        assert_eq!(table.full_code_len(), 4);
        let table = CodeTable::parse("开\tga\t5000\n一\tggll\t100000\n").unwrap();
        assert_eq!(table.full_code_len(), 4);
        assert_eq!(CodeTable::default().full_code_len(), 0);
    }

    #[test]
    fn normalizes_codes_to_lowercase() {
        let table = CodeTable::parse("开\tGA\t5000\n").unwrap();
        assert_eq!(table.lookup("ga", 10)[0].text, "开");
    }

    /// 随包五笔是 `.qj`：打包后单码的行序、词频与满码长度都不变。
    #[test]
    fn qj_round_trip_keeps_order_and_frequency() {
        let dir = std::env::temp_dir().join(format!("qingjian-code-table-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("wubi86.qj");
        let table =
            CodeTable::parse("工\ta\t100\n戈\ta\t900\n开发\tgant\t9000\n一\tggll\t50\n").unwrap();
        table.write_qj(&path, &Metadata::default()).unwrap();
        let packed = CodeTable::from_path(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let texts = |table: &CodeTable, code: &str| {
            table
                .lookup(code, 5)
                .into_iter()
                .map(|m| m.text.to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(texts(&packed, "a"), texts(&table, "a"));
        assert_eq!(texts(&packed, "gan"), ["开发"]);
        assert_eq!(packed.total_frequency(), table.total_frequency());
        assert_eq!(packed.full_code_len(), table.full_code_len());
    }
}
