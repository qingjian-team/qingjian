//! 词库：按拼音音节序列查词。
//!
//! 纯数据层，不依赖任何兄弟 crate。文件格式为 TSV：
//!
//! ```text
//! 词\t音节（空格分隔）\t词频
//! 开发\tkai fa\t9000
//! 开发\tkai1 fa1\t9000
//! ```
//!
//! 音节可以带数字声调（轻声写 5 或 0），查词时不看声调，声调存着给显示用（[`Tones`]）。
//!
//! `#` 开头为注释行，空行忽略。
//!
//! 内存布局面向「几十万到上百万条常驻」：词文本与拼音键各放一个连续 arena，
//! 词目只存偏移与词频，键排序后二分定位、顺序扫描前缀范围。
//!
//! 辅码码表（[`AuxCodeTable`]）是另一套数据：词 → 码的映射，按词文本排序 + 哈希索引定位（见 `aux_code_table` 模块）。
//! 另有两种旁支：形码码表 [`CodeTable`]（键是五笔编码，按前缀查）与英文词表 [`WordList`]。

#![forbid(unsafe_code)]

mod aux_code_table;
mod code_table;
mod dictionary;
mod error;
pub mod import;
mod matching;
mod pattern;
mod select;
mod tones;
mod word_list;

pub use aux_code_table::{
    AuxCodeLookup, AuxCodeTable, AuxCodeTableImport, AuxCodeTableImportReport, AuxCodeTableInfo,
    WordRules as AuxWordRules, aux_code_table_info, import_aux_code_table,
};
pub use code_table::CodeTable;
pub use dictionary::Dictionary;
pub use error::DictionaryError;
pub use matching::Match;
pub use pattern::{SyllablePattern, canonical_syllable};
pub use select::{SelectedDictionary, select_extra_dictionaries};
pub use tones::{Tones, marked, split_tone, strip_marks};
pub use word_list::WordList;

/// 随包基础主词库的文件名主干（`base.qj`）：主词库由各壳随包直接加载，不作为附加词库叠加。
pub const BASE_DICTIONARY: &str = "base";

/// 随包通用大词库的文件名主干（`dicts/general.qj`）：缺省打开，各壳加载时标成补充词库（[`Dictionary::set_secondary`]）。
pub const GENERAL_DICTIONARY: &str = "general";

/// 读取 `.qj` 词库头部的元数据版本号（只映射校验头部，不构建词典索引）；非 `.qj` 或未写版本返回 `None`。
pub fn dictionary_version(path: &std::path::Path) -> Option<String> {
    if path.extension().and_then(|e| e.to_str()) != Some("qj") {
        return None;
    }
    let container =
        qingjian_format::Container::open(path, qingjian_format::Kind::Dictionary).ok()?;
    let version = container.metadata().version.trim();
    (!version.is_empty()).then(|| version.to_owned())
}

/// 判断 `candidate` 版本是否严格新于 `current`（支持 `1.0.2`、`2026-12-01` 等点分/横杠分版本号）。
/// 空版本号绝不会新于任何版本；非空版本号视作新于空版本号。
pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    let candidate = candidate.trim().trim_start_matches(['v', 'V']);
    let current = current.trim().trim_start_matches(['v', 'V']);
    if candidate.is_empty() || candidate == current {
        return false;
    }
    if current.is_empty() {
        return true;
    }
    let mut a = candidate
        .split(['.', '-', '_', '+'])
        .filter(|part| !part.is_empty());
    let mut b = current
        .split(['.', '-', '_', '+'])
        .filter(|part| !part.is_empty());
    loop {
        match (a.next(), b.next()) {
            (Some(pa), Some(pb)) => {
                let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    _ => pa.cmp(pb),
                };
                if ord != std::cmp::Ordering::Equal {
                    return ord == std::cmp::Ordering::Greater;
                }
            }
            (Some(pa), None) => {
                // `1.0.1` 比 `1.0` 新；若多出的是纯 `0`（`1.0.0` vs `1.0`）继续看后续段
                if pa.parse::<u64>().ok() != Some(0) {
                    return true;
                }
            }
            (None, Some(_)) | (None, None) => return false,
        }
    }
}

#[cfg(test)]
mod version_tests {
    use super::is_newer_version;

    #[test]
    fn compares_semver_and_date_versions() {
        assert!(is_newer_version("1.0.2", "1.0.1"));
        assert!(is_newer_version("1.10.0", "1.2.9"));
        assert!(is_newer_version("v1.0.2", "1.0.1"));
        assert!(is_newer_version("2026-12-17", "2026-09-16"));
        assert!(is_newer_version("1.0.1", "1.0"));
        assert!(is_newer_version("1.0.0", ""));
        assert!(!is_newer_version("1.0.1", "1.0.1"));
        assert!(!is_newer_version("1.0.0", "1.0.1"));
        assert!(!is_newer_version("", "1.0.0"));
        assert!(!is_newer_version("", ""));
        assert!(!is_newer_version("1.0.0", "1.0"));
    }
}
