//! TSV → `.qj`：解析成内存结构后原样落盘，加上元数据；`model` 是三件套目录 → `.qjm`，`trigram` 是 `.ngram` → `.qjm`，
//! `codes` 是唯一带计算的一种（笔画表 + 词库 → 码表，见 `codes` 模块）。

use std::path::{Path, PathBuf};
use std::time::Instant;

use qingjian_core::Language;
use qingjian_dictionary::{CodeTable, Dictionary, WordList};
use qingjian_format::Metadata;
use qingjian_lm::TrigramModel;
use qingjian_translate::Glossary;

use crate::args::PackKind;
use crate::error::ConvertError;
use crate::lexicon::CLEANED_FILE;

/// 随包笔画码表的名称（`pack codes` 的元数据缺省值）。
const CODES_NAME: &str = "笔画";

/// 许可：CNS11643 筆順資料开放数据「政府資料開放授權條款第 1 版 / OFL-1.1」二选一，取 OFL-1.1。
const CODES_LICENSE: &str = "OFL-1.1";

/// 署名：与 `../qingjian-dicts/official/upstream/stroke/README.md` 的「随包时的许可合规」一致。
const CODES_ATTRIBUTION: &str = "CNS11643 全字庫筆順資料（數位發展部）";

/// 来源：全字庫开放数据的数据集页。
const CODES_SOURCE: &str = "https://data.gov.tw/dataset/5961";

/// `pack codes` 的三个路径（`model`、`wordlist`、`pronunciations`、`codetable` 只用 `output`）。都不给时都从 `out_dir` 里找。
#[derive(Debug, Default)]
pub struct CodePaths<'a> {
    /// 码表来源表（笔画 / 拼音 / 部首三套之一，`字\t码` 格式）。
    pub stroke: Option<&'a Path>,

    /// 码表方案：`stroke`（缺省）/ `pinyin` / `radical`，决定缺省文件名与元数据。
    pub scheme: Option<&'a str>,

    /// 取码用的词库。
    pub dict: Option<&'a Path>,

    /// 码表产物。
    pub output: Option<&'a Path>,
}

/// 打包一种数据。`inputs` 为空时从 `out_dir` 里找缺省的 TSV。
pub fn pack(
    kind: PackKind,
    inputs: &[PathBuf],
    paths: &CodePaths<'_>,
    language: &str,
    metadata: Metadata,
    out_dir: &Path,
) -> Result<(), ConvertError> {
    let metadata = Metadata {
        generator: format!("qingjian-dict-convert {}", env!("CARGO_PKG_VERSION")),
        ..metadata
    };
    // 只有 codes 自己带元数据缺省值（名称、许可、署名都是产品决定），别的种类仍然要显式给。
    if kind != PackKind::Codes && metadata.name.is_empty() {
        return Err(ConvertError::MissingName { kind: kind.name() });
    }
    let started = Instant::now();
    match kind {
        PackKind::Dict => {
            let dictionary = match inputs {
                [input] => Dictionary::from_path(input)?,
                // 缺省：dict.tsv，有青简词库已清洗的部分就合在一起（它不进分词词表，所以单放一个文件）
                [] => {
                    let mut tsv = std::fs::read_to_string(out_dir.join("dict.tsv"))?;
                    let cleaned = out_dir.join(CLEANED_FILE);
                    if cleaned.is_file() {
                        tsv.push('\n');
                        tsv.push_str(&std::fs::read_to_string(cleaned)?);
                    }
                    Dictionary::parse(&tsv)?
                }
                _ => {
                    let mut tsv = String::new();
                    for input in inputs {
                        tsv.push_str(&std::fs::read_to_string(input)?);
                        tsv.push('\n');
                    }
                    Dictionary::parse(&tsv)?
                }
            };
            let out = out_dir.join("dict.qj");
            dictionary.write_qj(&out, &metadata)?;
            report(&out, dictionary.len(), started);
        }
        PackKind::Glossary => {
            let language: Language = language.parse().map_err(|_| ConvertError::Format {
                path: PathBuf::from(language),
                line: 0,
                reason: "language must be en / ja / zh / es / de".to_owned(),
            })?;
            let input = inputs
                .first()
                .cloned()
                .unwrap_or_else(|| out_dir.join(format!("glossary-{}.tsv", language.code())));
            let glossary = Glossary::from_path(language, &input)?;
            let out = out_dir.join(format!("glossary-{}.qj", language.code()));
            glossary.write_qj(&out, &metadata)?;
            report(&out, glossary.len(), started);
        }
        PackKind::Wordlist | PackKind::Pronunciations | PackKind::Codetable => {
            let [input] = inputs else {
                return Err(ConvertError::Format {
                    path: PathBuf::from("--input"),
                    line: 0,
                    reason: format!("{} takes exactly one input TSV", kind.name()),
                });
            };
            let out = paths.output.map(Path::to_path_buf).unwrap_or_else(|| {
                let stem = input.file_stem().unwrap_or_default();
                out_dir.join(stem).with_extension("qj")
            });
            let entries = match kind {
                PackKind::Codetable => {
                    let table = CodeTable::from_path(input)?;
                    table.write_qj(&out, &metadata)?;
                    table.len()
                }
                PackKind::Pronunciations => {
                    let table = WordList::pronunciations_from_path(input)?;
                    table.write_qj(&out, &metadata)?;
                    table.len()
                }
                _ => {
                    let words = WordList::from_path(input)?;
                    words.write_qj(&out, &metadata)?;
                    words.len()
                }
            };
            report(&out, entries, started);
        }
        PackKind::Model => {
            let input = inputs
                .first()
                .cloned()
                .unwrap_or_else(|| PathBuf::from("data/models/hanzhang-zhiwei"));
            let out = paths
                .output
                .map(Path::to_path_buf)
                .unwrap_or_else(|| out_dir.join("model.qjm"));
            let parameters = qingjian_neural::qjm::pack(&input, &out, &metadata)?;
            report(
                &out,
                usize::try_from(parameters).unwrap_or(usize::MAX),
                started,
            );
        }
        PackKind::Trigram => {
            let [input] = inputs else {
                return Err(ConvertError::Format {
                    path: PathBuf::from("--input"),
                    line: 0,
                    reason: "trigram takes exactly one input .ngram or .qjm file".to_owned(),
                });
            };
            let out = paths.output.map(Path::to_path_buf).unwrap_or_else(|| {
                let stem = input.file_stem().unwrap_or_default();
                out_dir.join(stem).with_extension("qjm")
            });
            let model = TrigramModel::open(input)?;
            model.write_qjm(&out, &metadata)?;
            let total = model.unigram_count() + model.bigram_count() + model.trigram_count();
            report(&out, total, started);
        }
        PackKind::Codes => {
            // 三套原生码表：笔画 / 拼音 / 部首，统一 `字\t码` 表 → `.qj`
            let scheme = paths.scheme.unwrap_or("stroke");
            let table = paths
                .stroke
                .map(Path::to_path_buf)
                .unwrap_or_else(|| out_dir.join("codes").join(format!("{scheme}.tsv")));
            let dict = paths
                .dict
                .map(Path::to_path_buf)
                .unwrap_or_else(|| out_dir.join("dict.qj"));
            let out = paths
                .output
                .map(Path::to_path_buf)
                .unwrap_or_else(|| out_dir.join("codes").join(format!("{scheme}.qj")));
            crate::codes::build(
                &table,
                &dict,
                &out,
                &codes_metadata_for(metadata, &table, scheme),
            )?;
            write_aux_scheme_dir(&out, scheme)?;
        }
    }
    Ok(())
}

/// `pack codes` 的元数据缺省值：名称、许可、署名、来源都是这份产品数据的决定
/// （许可依据见 `docs/design/aux-code.md` 的「许可」一节），调用方不用重复给，给了的以给的为准。
/// 三套辅码方案的 `scheme.toml` 内容：名字、码表文件名、词码公式。
///
/// 词码规则三套一样——**每字取首码**：二字 2 码、三字 3 码、四字及以上取前三字与末字。
fn aux_scheme_toml(scheme: &str) -> Option<String> {
    let (name, license, description) = match scheme {
        "stroke" => (
            "笔画",
            "OFL-1.1",
            "单字前 4 笔 + 末笔；词组每字首笔。数据来自 CNS11643 筆順資料与大陆序覆盖表。",
        ),
        "pinyin" => (
            "拼音",
            "MIT",
            "单字取拼音首字母（多音字取常用读音）；词组每字首字母。数据来自 mozillazg/pinyin-data。",
        ),
        "radical" => (
            "部首",
            "CC BY 3.0",
            "单字取拆字表第一块部件（即部首）的读音首字母；词组每字部首首字母。数据来自開放詞典網拆字字典。",
        ),
        _ => return None,
    };
    let mut out = String::new();
    out.push_str("type = \"aux\"\n");
    out.push_str(&format!("name = \"{name}\"\n"));
    out.push_str(&format!("license = \"{license}\"\n"));
    out.push_str(&format!("description = \"{description}\"\n"));
    out.push_str("table = \"table.qj\"\n");
    // 二字各取首码、三字各取首码、四字及以上取前三字与末字（与笔画码表的取法一致）
    out.push_str("\n[words]\n2 = \"AaBa\"\n3 = \"AaBaCa\"\n4 = \"AaBaCaZa\"\n");
    Some(out)
}

/// 在 `.qj` 旁边写 `schemes/aux-<scheme>/`（`scheme.toml` + `table.qj`），打包时直接可用。
fn write_aux_scheme_dir(table_qj: &Path, scheme: &str) -> Result<(), ConvertError> {
    let Some(toml) = aux_scheme_toml(scheme) else {
        // 非内置方案（用户自己导的表）不生成方案目录
        return Ok(());
    };
    let root = table_qj
        .parent()
        .unwrap_or(Path::new("."))
        .join("schemes")
        .join(format!("aux-{scheme}"));
    std::fs::create_dir_all(&root)?;
    std::fs::write(root.join("scheme.toml"), toml)?;
    std::fs::copy(table_qj, root.join("table.qj"))?;
    tracing::info!(dir = %root.display(), "已写方案目录");
    Ok(())
}

/// 按方案取元数据的缺省值：名称 / 许可 / 署名 / 来源都是随包数据的决定。
fn codes_metadata_for(mut metadata: Metadata, table: &Path, scheme: &str) -> Metadata {
    let (name, license, attribution, source) = match scheme {
        "pinyin" => (
            "拼音",
            "MIT",
            "mozillazg/pinyin-data",
            "https://github.com/mozillazg/pinyin-data",
        ),
        "radical" => (
            "部首",
            "CC BY 3.0",
            "開放詞典網拆字字典",
            "https://github.com/rime/rime-essay",
        ),
        _ => (CODES_NAME, CODES_LICENSE, CODES_ATTRIBUTION, CODES_SOURCE),
    };
    if metadata.name.is_empty() {
        metadata.name = name.to_owned();
    }
    if metadata.license.is_empty() {
        metadata.license = license.to_owned();
    }
    if metadata.attribution.is_empty() {
        metadata.attribution = attribution.to_owned();
    }
    if metadata.source.is_empty() {
        metadata.source = source.to_owned();
    }
    codes_metadata(metadata, table)
}

fn codes_metadata(mut metadata: Metadata, stroke: &Path) -> Metadata {
    if metadata.name.is_empty() {
        metadata.name = CODES_NAME.to_owned();
    }
    if metadata.license.is_empty() {
        metadata.license = CODES_LICENSE.to_owned();
    }
    if metadata.attribution.is_empty() {
        metadata.attribution = CODES_ATTRIBUTION.to_owned();
    }
    if metadata.source.is_empty() {
        metadata.source = CODES_SOURCE.to_owned();
    }
    if metadata.version.is_empty() {
        // 上游没有版本号：取笔画表（CNS 筆順資料的快照）的日期当数据版本。
        metadata.version = source_date(stroke)
            .map(|date| date.to_string())
            .unwrap_or_default();
    }
    metadata
}

/// 文件的日期（本地时区）；拿不到时 `None`。
fn source_date(path: &Path) -> Option<jiff::civil::Date> {
    let modified = std::fs::metadata(path).ok()?.modified().ok()?;
    let seconds = modified
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_secs();
    let stamp = jiff::Timestamp::from_second(i64::try_from(seconds).ok()?).ok()?;
    Some(stamp.to_zoned_datetime(jiff::tz::TimeZone::system()).date())
}

fn report(out: &Path, entries: usize, started: Instant) {
    let size = std::fs::metadata(out).map(|m| m.len()).unwrap_or(0);
    tracing::info!(
        out = %out.display(),
        entries,
        size_mb = size / 1_000_000,
        elapsed_ms = started.elapsed().as_millis(),
        "已打包"
    );
}

/// 每个 `.qj` 压成 `<out_dir>/<主干>.qjz`。
pub fn qjz(inputs: &[PathBuf], out_dir: &Path) -> Result<(), ConvertError> {
    std::fs::create_dir_all(out_dir)?;
    for input in inputs {
        let stem = input
            .file_stem()
            .unwrap_or(input.as_os_str())
            .to_string_lossy();
        let output = out_dir.join(format!("{stem}.qjz"));
        qingjian_format::qjz::compress(input, &output)?;
        tracing::info!(
            input = %input.display(),
            output = %output.display(),
            bytes = std::fs::metadata(&output)?.len(),
            "compressed"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::aux_scheme_toml;

    /// 生成的 `scheme.toml` 必须能被 TOML 解析，且四样东西齐全：
    /// `type`、`name`、`table`、`[words]` 的三条公式。
    #[test]
    fn generated_scheme_toml_is_well_formed() {
        for scheme in ["stroke", "pinyin", "radical"] {
            let text = aux_scheme_toml(scheme).expect("内置方案应当有模板");
            let value: toml::Value = toml::from_str(&text).expect("生成的 scheme.toml 应当能解析");
            assert_eq!(value.get("type").and_then(|v| v.as_str()), Some("aux"));
            assert!(
                value
                    .get("name")
                    .and_then(|v| v.as_str())
                    .is_some_and(|s| !s.is_empty()),
                "{scheme}: 名字不能空"
            );
            assert_eq!(
                value.get("table").and_then(|v| v.as_str()),
                Some("table.qj")
            );
            let words = value
                .get("words")
                .and_then(|v| v.as_table())
                .expect("应当有 [words]");
            assert_eq!(words.get("2").and_then(|v| v.as_str()), Some("AaBa"));
            assert_eq!(words.get("3").and_then(|v| v.as_str()), Some("AaBaCa"));
            assert_eq!(words.get("4").and_then(|v| v.as_str()), Some("AaBaCaZa"));
        }
    }

    /// 不是内置方案（用户自己导的）不生成方案目录。
    #[test]
    fn no_template_for_unknown_schemes() {
        assert!(aux_scheme_toml("my-own").is_none());
    }
}
