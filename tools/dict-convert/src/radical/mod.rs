//! 部首码表：拆字表（u 模式用的那份）→ `codes/radical.tsv`。
//!
//! 取码规则照「参考 u 模式」定，不另造编码体系：
//!
//! - 一个字拆成几块时，**第一块**就是它的部首（`你` → 人、`的` → 白、`我` → 手）；
//! - 码是这一块**读音的首字母**（`人` → `r`），与拼音辅码同一套键位，用户不用另学；
//! - 一个字的拆法有几种（`我` 拆成「手戈 / 扌戈 / 才戈」），取第一种；
//! - 第一块查不到读音就不给码，记一条统计 —— 不拿后面的部件凑；
//! - 只出白名单里的字，按表序排列。
//!
//! 数据来源：`crates/qingjian-core/data/chaizi.tsv`（開放詞典網拆字字典，CC BY 3.0，与 u 模式同一份）。

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;

mod options;
mod tests;

pub use crate::radical::options::RadicalOptions;

use crate::error::ConvertError;
use crate::pinyin::PinyinTable;

/// 拆字表里一个字的第一块部件。
pub struct RadicalTable {
    /// 字 → 部首（第一块部件）
    radicals: HashMap<char, char>,
}

impl RadicalTable {
    /// 读 `chaizi.tsv`：每行 `字\t读音\t拆法部件\t拆法读音\t来源`，拆法之间用空格分，
    /// 一个拆法里的部件用 `'` 连着（`白勺`、`亻尔`）。
    pub fn parse(text: &str) -> Self {
        let mut radicals = HashMap::new();
        for line in text.lines() {
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut fields = line.split('\t');
            let Some(ch) = fields.next().and_then(|f| f.chars().next()) else {
                continue;
            };
            let _reading = fields.next();
            let Some(splits) = fields.next() else {
                continue;
            };
            let Some(first_split) = splits.split(' ').next() else {
                continue;
            };
            let Some(part) = first_split
                .split('\'')
                .next()
                .and_then(|p| p.chars().next())
            else {
                continue;
            };
            radicals.entry(ch).or_insert(part);
        }
        Self { radicals }
    }

    pub fn from_path(path: &Path) -> Result<Self, ConvertError> {
        let text = fs::read_to_string(path)?;
        Ok(Self::parse(&text))
    }

    /// 字 → 第一块部件。
    pub fn radical_of(&self, ch: char) -> Option<char> {
        self.radicals.get(&ch).copied()
    }

    pub fn len(&self) -> usize {
        self.radicals.len()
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

/// 跑 `radical` 子命令。
pub fn convert(options: &RadicalOptions, out_dir: &Path) -> Result<(), ConvertError> {
    let table = RadicalTable::from_path(&options.chaizi)?;
    let pinyin = PinyinTable::from_path(&options.data)?;
    let order = read_filter(&options.filter)?;

    let mut out =
        String::from("# 字\t部首读音首字母（由 tools/dict-convert radical 生成，勿手改）\n");
    let mut written = 0usize;
    let mut no_split = 0usize;
    let mut no_reading = 0usize;
    for ch in &order {
        let Some(part) = table.radical_of(*ch) else {
            no_split += 1;
            continue;
        };
        let Some(initial) = pinyin.initial(part) else {
            no_reading += 1;
            continue;
        };
        let _ = writeln!(out, "{ch}\t{initial}");
        written += 1;
    }

    let path = out_dir.join(&options.out);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, out)?;

    tracing::info!(
        written,
        parsed = table.len(),
        no_split,
        no_reading,
        path = %path.display(),
        "部首码表已生成"
    );
    Ok(())
}
