//! 装配移动端引擎：词库、学习数据、语言模型、释义表与 emoji 表的加载。

use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use qingjian_core::{EmojiTable, Engine, Language};
use qingjian_dictionary::{Dictionary, WordList};
use qingjian_learning::{FrequencyLearner, PhraseBook, UsageStats, VocabularyBook};
use qingjian_lm::LanguageModelFiles;
use qingjian_translate::{Glossary, LayeredTranslator, PersonalGlossary};

use crate::error::MobileError;

/// 已挂载的附加词库或释义表文件签名（路径、修改时间、字节长度）。
pub(in crate::session) type MountedFile = (PathBuf, Option<SystemTime>, u64);

/// 五笔码表文件名（随包数据目录顶层，与 Android / PC 一致）。
pub(in crate::session) const WUBI_TABLE_FILE: &str = "wubi86.qj";

/// 输入日志里五笔的方案键。
pub(in crate::session) const WUBI_LOG_KEY: &str = "wubi";

/// 装配移动端轻量 `Engine`：
/// - `data_dir` 放随包只读数据（`dict.qj`、`zhangju-lite.qjm`、`english.qj`、`glossary-en.qj`、`emoji-zh.tsv`、`reigns.tsv`、`chars/`），
///   `.qj` / `.qjm` 均走只读 mmap，不计入 iOS `phys_footprint` 匿名内存。
/// - `user_dir` 可选；提供时加载个人词频、生词与统计（如 iOS App Group 共享目录或 Android 私有目录）。
pub fn assemble_mobile_engine(
    data_dir: &Path,
    user_dir: Option<&Path>,
) -> Result<Engine, MobileError> {
    let started = Instant::now();
    let dict_path = packed_or_tsv(data_dir, "dict");
    let dictionary = Dictionary::from_path(&dict_path)?;
    tracing::info!(
        entries = dictionary.len(),
        path = %dict_path.display(),
        load_ms = started.elapsed().as_millis(),
        "mobile dictionary loaded"
    );

    let mut engine = Engine::new(dictionary);

    if let Some(dir) = user_dir {
        let learner_path = dir.join("user.tsv");
        let learner = match FrequencyLearner::from_path(&learner_path) {
            Ok(learner) => learner,
            Err(error) => {
                tracing::warn!(%error, path = %learner_path.display(), "failed to read learning data, learning in memory only");
                FrequencyLearner::default()
            }
        };
        engine = engine
            .with_learner(Box::new(learner))
            .with_usage_meter(Box::new(UsageStats::open(dir)))
            .with_vocabulary_tracker(Box::new(VocabularyBook::open(dir.join("user-vocab.tsv"))));
        if let Err(error) = engine.set_custom_phrases(PhraseBook::open(dir).custom_phrases()) {
            tracing::warn!(%error, "failed to attach phrase input codes");
        }
    }

    let reigns_path = data_dir.join("reigns.tsv");
    if reigns_path.is_file() {
        engine.load_reigns(&reigns_path);
    }
    let misreadings_path = data_dir.join("misreadings.tsv");
    if misreadings_path.is_file() {
        engine.load_misreadings(&misreadings_path);
    }
    engine.set_char_tables(data_dir.join("chars"));

    let english_path = packed_or_tsv(data_dir, "english");
    if english_path.is_file() {
        match WordList::from_path(&english_path) {
            Ok(words) => engine = engine.with_english(words),
            Err(error) => tracing::warn!(%error, "english word list failed to load"),
        }
    }

    let en_glossary = packed_or_tsv(data_dir, "glossary-en");
    if en_glossary.is_file() {
        match Glossary::from_path(Language::English, &en_glossary) {
            Ok(bundled) => {
                if let Some(dir) = user_dir {
                    let personal =
                        PersonalGlossary::open(Language::English, dir.join("user-glossary-en.tsv"));
                    engine.set_translator(Box::new(LayeredTranslator::new(bundled, personal)));
                } else {
                    engine.set_translator(Box::new(bundled));
                }
            }
            Err(error) => tracing::warn!(%error, "english glossary failed to load"),
        }
    }

    let zh_glossary = packed_or_tsv(data_dir, "glossary-zh");
    if zh_glossary.is_file() {
        match Glossary::from_path(Language::Chinese, &zh_glossary) {
            Ok(glossary) => engine = engine.with_english_translator(Box::new(glossary)),
            Err(error) => tracing::warn!(%error, "english-chinese glossary failed to load"),
        }
    }

    if let Some(table) = load_emoji(data_dir) {
        engine = engine.with_emoji(table);
    }

    if let Some(files) = LanguageModelFiles::find_lite(data_dir) {
        let lm_start = Instant::now();
        match files.load() {
            Ok(model) => {
                tracing::info!(
                    load_ms = lm_start.elapsed().as_millis(),
                    "mobile sentence model loaded"
                );
                engine = engine.with_language_model(Box::new(model));
            }
            Err(error) => {
                tracing::warn!(%error, "sentence model failed to load, falling back to frequency-only sentences")
            }
        }
    }

    Ok(engine)
}

pub(in crate::session) fn mounted_sig(path: PathBuf) -> MountedFile {
    let meta = std::fs::metadata(&path).ok();
    let modified = meta.as_ref().and_then(|m| m.modified().ok());
    let len = meta.map_or(0, |m| m.len());
    (path, modified, len)
}

pub(in crate::session) fn list_qj_files(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(String, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "qj"))
        .filter_map(|path| {
            let stem = path.file_stem()?.to_str()?.to_owned();
            (!stem.starts_with('.')).then_some((stem, path))
        })
        .collect();
    files.sort();
    files
}

pub(in crate::session) fn packed_or_tsv(data_dir: &Path, stem: &str) -> PathBuf {
    let packed = data_dir.join(format!("{stem}.qj"));
    if packed.is_file() {
        packed
    } else {
        data_dir.join(format!("{stem}.tsv"))
    }
}

fn load_emoji(data_dir: &Path) -> Option<EmojiTable> {
    let mut merged: Option<EmojiTable> = None;
    for name in ["emoji-zh.tsv", "emoji-en.tsv"] {
        let path = data_dir.join(name);
        if !path.is_file() {
            continue;
        }
        match EmojiTable::from_path(&path) {
            Ok(table) => match &mut merged {
                Some(all) => all.merge(table),
                None => merged = Some(table),
            },
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "emoji table failed to load, skipping")
            }
        }
    }
    merged
}
