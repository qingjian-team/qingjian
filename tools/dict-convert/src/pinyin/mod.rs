//! 拼音码表：`pinyin-data.txt`（mozillazg/pinyin-data，MIT）→ `codes/pinyin.tsv`。
//!
//! 取码规则（与 `docs/plan/aux-code-native-schemes.md` 一致）：
//!
//! - 单字：拼音首字母。多音字取**第一个**读音（该数据源的常用读音排在前面），并计入统计；
//! - 不是汉字的条目（数据里带拼音的符号、数字等）只要在字表白名单里就照出；
//! - 只出白名单里的字，按表序排列 —— 与 `stroke` 子命令同一套口径，两套表因此可以互换着用。
//!
//! 词组不在这里取：`pack codes` 按每字首字母拼（与笔画的「每字首笔」同一形状）。

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

mod options;
mod tests;

pub use crate::pinyin::options::PinyinOptions;

use crate::error::ConvertError;

/// 带调元音折成不带调的 ASCII（`ā` → `a`，`ǖ` → `u`）。
///
/// 数据源里 `阿` 的读音是 `ā`：直接拿首字符判 ASCII 会被整批丢掉（阿、爱、安、二、欧 这些
/// 零声母字全是这样），所以先折再取。
fn without_tone(c: char) -> Option<char> {
    Some(match c {
        'ā' | 'á' | 'ǎ' | 'à' => 'a',
        'ē' | 'é' | 'ě' | 'è' | 'ê' | 'ế' | 'ề' => 'e',
        'ī' | 'í' | 'ǐ' | 'ì' => 'i',
        'ō' | 'ó' | 'ǒ' | 'ò' => 'o',
        'ū' | 'ú' | 'ǔ' | 'ù' => 'u',
        'ǖ' | 'ǘ' | 'ǚ' | 'ǜ' | 'ü' => 'v',
        'ń' | 'ň' | 'ǹ' => 'n',
        'ḿ' => 'm',
        c if c.is_ascii_alphabetic() => c,
        _ => return None,
    })
}

/// 一条拼音数据：字 → 首字母。
pub struct PinyinTable {
    initials: HashMap<char, char>,
    /// 多音字个数，只用于统计输出。
    polyphonic: usize,
}

impl PinyinTable {
    /// 读 mozillazg 的 `pinyin-data.txt`。
    pub fn parse(text: &str) -> Self {
        let mut initials = HashMap::new();
        let mut polyphonic = 0;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            // `U+3400: qiū  # 㐀`
            let Some((code, rest)) = line.split_once(':') else {
                continue;
            };
            let Some(hex) = code.trim().strip_prefix("U+") else {
                continue;
            };
            let Ok(cp) = u32::from_str_radix(hex, 16) else {
                continue;
            };
            let Some(ch) = char::from_u32(cp) else {
                continue;
            };
            let readings = rest.split('#').next().unwrap_or("").trim();
            let mut parts = readings.split(',').map(str::trim).filter(|p| !p.is_empty());
            let Some(first) = parts.next() else {
                continue;
            };
            if parts.next().is_some() {
                polyphonic += 1;
            }
            let Some(initial) = first.chars().find_map(without_tone) else {
                continue;
            };
            initials.insert(ch, initial.to_ascii_lowercase());
        }
        Self {
            initials,
            polyphonic,
        }
    }

    pub fn from_path(path: &Path) -> Result<Self, ConvertError> {
        let text = fs::read_to_string(path)?;
        Ok(Self::parse(&text))
    }

    /// 字 → 首字母。
    pub fn initial(&self, ch: char) -> Option<char> {
        self.initials.get(&ch).copied()
    }

    /// 数据源里解析出的字数（含不在白名单里的）。
    pub fn parsed(&self) -> usize {
        self.initials.len()
    }

    pub fn polyphonic(&self) -> usize {
        self.polyphonic
    }
}

/// 读白名单：每行第一个字段是字（TSV）。
fn read_filter(paths: &[std::path::PathBuf]) -> Result<Vec<char>, ConvertError> {
    let mut order = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for path in paths {
        let file = fs::File::open(path)?;
        for line in BufReader::new(file).lines() {
            let line = line?;
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let first = line.split('\t').next().unwrap_or("").trim();
            if let Some(ch) = first.chars().next()
                && seen.insert(ch)
            {
                order.push(ch);
            }
        }
    }
    Ok(order)
}

/// 跑 `pinyin` 子命令，返回给人看的一行统计。
pub fn convert(options: &PinyinOptions, out_dir: &Path) -> Result<(), ConvertError> {
    let table = PinyinTable::from_path(&options.data)?;
    let order = read_filter(&options.filter)?;

    let mut out = String::from("# 字\t拼音首字母（由 tools/dict-convert pinyin 生成，勿手改）\n");
    let mut written = 0usize;
    let mut missing = 0usize;
    for ch in &order {
        match table.initial(*ch) {
            Some(initial) => {
                let _ = writeln!(out, "{ch}\t{initial}");
                written += 1;
            }
            None => missing += 1,
        }
    }

    let path = out_dir.join(&options.out);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, out)?;

    tracing::info!(
        written,
        parsed = table.parsed(),
        polyphonic = table.polyphonic(),
        missing,
        path = %path.display(),
        "拼音码表已生成"
    );
    Ok(())
}
