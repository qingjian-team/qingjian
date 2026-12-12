//! 部首码表：拆字表（u 模式用的那份）→ `codes/radical.tsv`。
//!
//! 取码规则照「参考 u 模式」定，不另造编码体系：
//!
//! - 一个字拆成几块时，**第一块**就是它的部首（`你` → 人、`的` → 白、`我` → 手）；
//! - 码是这一块**读音的首字母**（`人` → `r`），与键盘上的拼音首字母同一套键位，用户不用另学；
//! - 一个字的拆法有几种（`我` 拆成「手戈 / 扌戈 / 才戈」），取第一种；
//! - 只有拆字表第 4 列（拆法读音）能给码；那一列缺项或首字母不是 ASCII 字母的字**不出码**，记一条统计 ——
//!   不拿第 3 列的部件**字符**凑（`pack codes` 只认单个小写字母，汉字会直接报错）；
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

/// 拆字表里一个字的第一块部件的读音首字母。
pub struct RadicalTable {
    /// 字 → 部首（第一块部件）读音的首字母
    initials: HashMap<char, char>,
}

impl RadicalTable {
    /// 读 `chaizi.tsv`：每行 `字\t读音\t拆法部件\t拆法读音\t来源`。
    ///
    /// 码只取第 4 列（拆法读音）里第一组拆法的第一个字母——那一列本来就是 ASCII 读音。
    /// 第 4 列缺项、或首字母不是 ASCII 字母的字直接不收：不能拿第 3 列的部件**字符**顶，
    /// 码表只允许单个小写字母。
    pub fn parse(text: &str) -> Self {
        let mut initials = HashMap::new();
        for line in text.lines() {
            let line = line.trim_end();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let Some(ch) = fields.first().and_then(|f| f.chars().next()) else {
                continue;
            };
            // 第 4 列：`bs'yr` 这种，取第一组拆法的第一个字节
            let Some(initial) = fields
                .get(3)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .and_then(|s| s.split(' ').next())
                .and_then(|first| first.chars().next())
                .filter(char::is_ascii_alphabetic)
                .map(|c| c.to_ascii_lowercase())
            else {
                continue;
            };
            initials.entry(ch).or_insert(initial);
        }
        Self { initials }
    }

    pub fn from_path(path: &Path) -> Result<Self, ConvertError> {
        let text = fs::read_to_string(path)?;
        Ok(Self::parse(&text))
    }

    /// 字 → 部首读音首字母。
    pub fn initial_of(&self, ch: char) -> Option<char> {
        self.initials.get(&ch).copied()
    }

    pub fn len(&self) -> usize {
        self.initials.len()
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
    let order = read_filter(&options.filter)?;

    let mut out =
        String::from("# 字\t部首读音首字母（由 tools/dict-convert radical 生成，勿手改）\n");
    let mut written = 0usize;
    let mut no_reading = 0usize;
    for ch in &order {
        let Some(initial) = table.initial_of(*ch) else {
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
        no_reading,
        path = %path.display(),
        "radical code table written"
    );
    Ok(())
}
