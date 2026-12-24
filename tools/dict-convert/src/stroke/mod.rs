//! 笔顺表：汉字笔画排序数据库（takushun-wu/han-ideographs-stroke-order，CC0，按 GF 0023—2020）→ `chars/stroke-order.tsv`，
//! 问字模式与辅码的笔画码表共用。
//!
//! 产物每行 `字\t序列`，只给辅码用的字第三列写 `aux`：h 横（含提）/ s 竖（含竖钩）/ p 撇 / n 点与捺 / z 折。
//! 收哪些字由三张表定：
//!
//! 1. `--filter`：字表白名单，只出表里的字，按表序排列；
//! 2. `--fanjian`：繁简索引，白名单里的繁体字形并到简体主键；
//! 3. `--aux-filter`：辅码要覆盖的字表，里面被并走的字补在末尾，标 `aux`。
//!
//! 数据来源与许可见 `../qingjian-dicts/official/upstream/stroke/README.md`。

mod options;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::error::ConvertError;

pub use crate::stroke::options::StrokeOptions;

/// 繁简索引里「没有对应简体」的占位。
const NO_SIMPLIFIED: char = '□';

/// 生成笔顺表。
pub fn convert(options: &StrokeOptions, out_dir: &Path) -> Result<(), ConvertError> {
    let sequences = read_order(&options.source)?;
    let simplified = read_fanjian(&options.fanjian)?;
    let table = read_filter(&options.filter, &simplified)?;
    // 被并到简体主键的字问字模式不出，辅码仍要能打
    let merged: Vec<char> = {
        let kept: HashSet<char> = table.iter().copied().collect();
        read_filter(std::slice::from_ref(&options.aux_filter), &HashMap::new())?
            .into_iter()
            .filter(|ch| !kept.contains(ch))
            .collect()
    };

    let out = options
        .output
        .clone()
        .unwrap_or_else(|| out_dir.join("chars").join("stroke-order.tsv"));
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut writer = BufWriter::new(File::create(&out)?);
    let mut written = 0usize;
    let mut missing = 0usize;
    let rows = table
        .iter()
        .map(|ch| (ch, ""))
        .chain(merged.iter().map(|ch| (ch, "\taux")));
    for (ch, mark) in rows {
        match sequences.get(ch) {
            Some(sequence) => {
                writeln!(writer, "{ch}\t{sequence}{mark}")?;
                written += 1;
            }
            None => missing += 1,
        }
    }
    writer.flush()?;
    tracing::info!(
        out = %out.display(),
        source_entries = sequences.len(),
        entries = written,
        dropped_no_sequence = missing,
        "stroke order table written"
    );
    Ok(())
}

/// 读上游的 `order.tsv`：`序号\t字\tU+码点\t笔画数\t12345 序列\t…`，同一个字取先出现的那条。
fn read_order(path: &Path) -> Result<HashMap<char, String>, ConvertError> {
    let mut sequences = HashMap::new();
    for (index, line) in lines_of(path)?.enumerate() {
        let line = line?;
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let &[_, ch, _, count, digits, ..] = fields.as_slice() else {
            return Err(malformed(path, index + 1, "expected at least five fields"));
        };
        // 带异体选择符的字形不是单个字符，打不出来
        let Some(ch) = single_char(ch) else {
            continue;
        };
        let keys: Option<String> = digits.chars().map(key).collect();
        let Some(keys) = keys.filter(|keys| !keys.is_empty()) else {
            return Err(malformed(
                path,
                index + 1,
                "stroke sequence must be digits 1-5",
            ));
        };
        if count.parse() != Ok(keys.len()) {
            return Err(malformed(
                path,
                index + 1,
                "stroke count differs from the sequence length",
            ));
        }
        sequences.entry(ch).or_insert(keys);
    }
    Ok(sequences)
}

/// 国标笔画编号转成键位：`1` 横 `h`、`2` 竖 `s`、`3` 撇 `p`、`4` 点与捺 `n`、`5` 折 `z`。
fn key(digit: char) -> Option<char> {
    match digit {
        '1' => Some('h'),
        '2' => Some('s'),
        '3' => Some('p'),
        '4' => Some('n'),
        '5' => Some('z'),
        _ => None,
    }
}

/// 读繁简索引：繁体字形 → 简体主键。没有对应简体的字不在内，照原字出。
fn read_fanjian(path: &Path) -> Result<HashMap<char, char>, ConvertError> {
    let mut map = HashMap::new();
    for line in lines_of(path)? {
        let line = line?;
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let (Some(from), Some(to)) = (
            fields.next().and_then(single_char),
            fields.next().and_then(single_char),
        ) else {
            continue;
        };
        if from != to && to != NO_SIMPLIFIED {
            map.insert(from, to);
        }
    }
    Ok(map)
}

/// 读字表白名单：一行一个字（第一列），别的列忽略；表序即输出序。给多张表就按下标顺序拼接，
/// 同一个字只留先出现的那次。
fn read_filter(
    paths: &[PathBuf],
    simplified: &HashMap<char, char>,
) -> Result<Vec<char>, ConvertError> {
    let mut chars = Vec::new();
    let mut seen = HashSet::new();
    for path in paths {
        for line in lines_of(path)? {
            let line = line?;
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some(ch) = single_char(line.split('\t').next().unwrap_or_default()) else {
                continue;
            };
            // 繁体字形并到简体主键：內 落到 内，円 落到 圆
            let ch = simplified.get(&ch).copied().unwrap_or(ch);
            if seen.insert(ch) {
                chars.push(ch);
            }
        }
    }
    Ok(chars)
}

/// 第一个字段就是一个字（字表与笔顺表都按这个口径认行）。
pub(crate) fn single_char(field: &str) -> Option<char> {
    let mut chars = field.chars();
    let ch = chars.next()?;
    chars.next().is_none().then_some(ch)
}

/// 表里的坏行。
pub(crate) fn malformed(path: &Path, line: usize, reason: &str) -> ConvertError {
    ConvertError::Format {
        path: path.to_owned(),
        line,
        reason: reason.to_owned(),
    }
}

/// 按行读一个文件。
fn lines_of(path: &Path) -> Result<std::io::Lines<BufReader<File>>, ConvertError> {
    Ok(BufReader::new(File::open(path)?).lines())
}
