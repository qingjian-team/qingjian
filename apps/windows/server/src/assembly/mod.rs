//! 装配 Engine：Server 里唯一知道具体 Translator / Learner 类型的地方，装的东西与 macOS 的 `host::init` 一致。

mod language_model;
mod spec;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use qingjian_core::{EmojiTable, Engine, Language};
use qingjian_dictionary::{Dictionary, WordList};
use qingjian_learning::{FrequencyLearner, InputLog, PanelUsage, UsageStats, VocabularyBook};
use qingjian_platform::code_tables::AuxCodeSources;
use qingjian_platform::pronunciations::load_english_pronunciations;
use qingjian_platform::{Config, UserDirs, extra_dictionaries};
use qingjian_translate::{Glossary, LayeredTranslator, PersonalGlossary, downloaded_glossary};

use crate::error::ServerError;

pub use self::language_model::LanguageModelFiles;
pub use self::spec::AssemblySpec;

/// 旧版随知意下载的外部三元模型目录名：随包已内置含章·章句三元模型，启动时清理残留。
const LEGACY_ZHIYI_NGRAM_DIR: &str = "zhiyi-ngram";

pub fn assemble(spec: &AssemblySpec) -> Result<Engine, ServerError> {
    let started = Instant::now();
    let dictionary = Dictionary::from_path(&spec.dict)?;
    let learner = match &spec.user {
        Some(user) => load_learner(&user.learning()),
        None => FrequencyLearner::default(),
    };
    tracing::info!(
        entries = dictionary.len(),
        learned = learner.len(),
        dictionary_ms = started.elapsed().as_millis(),
        "dictionary and learning data loaded"
    );
    let mut engine = Engine::new(dictionary).with_learner(Box::new(learner));
    if let Some((language, path)) = &spec.glossary {
        engine = engine.with_translator(Box::new(load_glossary(
            *language,
            path,
            spec.user.as_ref().map(UserDirs::learning).as_deref(),
        )?));
    }
    if let Some(user) = &spec.user {
        let records = user.records();
        engine = engine
            .with_usage_meter(Box::new(UsageStats::open(&records)))
            .with_panel_history(Box::new(PanelUsage::open(&records)))
            .with_vocabulary_tracker(Box::new(VocabularyBook::open(
                records.join("user-vocab.tsv"),
            )));
        if spec.input_log {
            let path = user.input_log();
            tracing::info!(path = %path.display(), "input log enabled");
            engine = engine.with_input_logger(Box::new(InputLog::open(path)));
        }
    }
    let custom_dicts = spec.user.as_ref().map(UserDirs::custom_dicts);
    let downloaded_dicts = spec.user.as_ref().map(UserDirs::downloaded_dicts);
    let custom_dirs: Vec<&Path> = custom_dicts.iter().map(PathBuf::as_path).collect();
    let download_dirs: Vec<&Path> = downloaded_dicts.iter().map(PathBuf::as_path).collect();
    engine.set_extra_dictionaries(extra_dictionaries::load(
        spec.bundled_dicts_dir.as_deref(),
        &custom_dirs,
        &download_dirs,
        &spec.dictionaries,
    ));
    // 用户导入的年号表：读不出来就日志里报一句、功能关掉，不影响启动
    if let Some(user) = &spec.user {
        let path = user.reigns();
        match std::fs::read_to_string(&path) {
            Ok(text) => match qingjian_core::shortcut::ReignTable::parse(&text) {
                Ok(table) => {
                    tracing::info!(path = %path.display(), rows = table.len(), "reign table loaded");
                    engine.set_reigns(table);
                }
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "reign table rejected");
                }
            },
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                tracing::warn!(path = %path.display(), %error, "reign table unreadable");
            }
        }
    }
    engine.set_blocked_words(spec.dictionaries.blocked.clone());
    engine.set_base_words(spec.dictionaries.base);
    let aux_sources = AuxCodeSources {
        bundled_codes: spec.bundled_codes_dir.clone(),
        user_codes: spec.user.as_ref().map(UserDirs::code_tables),
        bundled_schemes: spec.bundled_schemes_dir.clone(),
        user_dir: spec.user.as_ref().map(UserDirs::custom),
    };
    engine.set_aux_codes(aux_sources.load(&spec.aux_code));
    if let Some(glossary) = spec
        .english_glossary
        .as_deref()
        .and_then(load_english_glossary)
    {
        engine = engine.with_english_translator(Box::new(glossary));
    }
    if let Some(path) = &spec.english {
        let words = WordList::from_path(path)?;
        tracing::info!(words = words.len(), "english word list loaded");
        engine = engine.with_english(words);
    }
    if let Some(path) = &spec.english_ipa {
        engine.set_english_pronunciations(load_english_pronunciations(path));
    }
    if let Some(table) = load_emoji(&spec.emoji) {
        tracing::info!(words = table.len(), "emoji table loaded");
        engine = engine.with_emoji(table);
    }
    if let Some(files) = &spec.language_model {
        let started = Instant::now();
        let model = files.load()?;
        let meta = model.metadata();
        tracing::info!(
            name = meta.map_or("raw", |m| m.name.as_str()),
            version = meta.map_or("raw", |m| m.version.as_str()),
            load_ms = started.elapsed().as_millis(),
            "trigram language model loaded"
        );
        engine.set_phrase_model(Some(Arc::clone(&model) as _));
        engine = engine.with_language_model(Box::new(model));
        if let Some(user) = &spec.user {
            cleanup_legacy_zhiyi_ngram(&user.models());
        }
    }
    Ok(engine)
}

/// 随包已切换为含章·章句三元模型，清理旧版本遗留在 `downloads\models\zhiyi-ngram\` 下的外部 `zh.ngram` 及缓存。
fn cleanup_legacy_zhiyi_ngram(models: &Path) {
    let dir = models.join(LEGACY_ZHIYI_NGRAM_DIR);
    if !dir.exists() {
        return;
    }
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => tracing::info!(path = %dir.display(), "removed legacy zhiyi-ngram directory"),
        Err(error) => {
            tracing::warn!(path = %dir.display(), %error, "failed to remove legacy zhiyi-ngram directory");
        }
    }
}

/// 读不了就退回只在内存里学，不拿空表覆盖用户文件。
fn load_learner(dir: &Path) -> FrequencyLearner {
    let path = dir.join("user.tsv");
    match FrequencyLearner::from_path(&path) {
        Ok(learner) => learner,
        Err(error) => {
            tracing::error!(path = %path.display(), %error, "学习数据读取失败，本次只在内存里学习");
            FrequencyLearner::default()
        }
    }
}

/// 配置里的学习语言；`off` 为 `None`（不显示译文），写得不认识按英文。
pub fn learning_language(config: &Config) -> Option<Language> {
    if config.general.learning_language_off() {
        return None;
    }
    let code = &config.general.learning_language;
    Some(code.parse().unwrap_or_else(|_| {
        tracing::warn!(code, "不认识的学习语言，按英文");
        Language::English
    }))
}

/// 某语言的释义表：设置页下载的（`downloads\glossaries\`，`downloads` 是下载目录）优先，其次 `<root>/data/generated/` 打包过的 `.qj`，
/// 再次同一目录里开发时导出的 TSV；都没有为 `None`。
///
/// 启动装配（main）与热加载（swap_translator）都走这里。中文那张是英→中表，缺失本就可选、保持静默；
/// 其他学习语言几处都缺时警告一条——只陈述查找事实，不断言后果，
/// 因为两种语境后果不同：启动装配时是候选旁不显示译文；热加载时旧译文继续显示（由
/// reload/mod.rs 那条「没有这门语言的释义表，学习语言不变」说明）。
pub fn glossary_file(root: &Path, downloads: Option<&Path>, language: Language) -> Option<PathBuf> {
    let code = language.code();
    let candidates = [
        downloads.map(|dir| downloaded_glossary(dir, language)),
        Some(
            root.join("data/generated")
                .join(format!("glossary-{code}.qj")),
        ),
        Some(
            root.join("data/generated")
                .join(format!("glossary-{code}.tsv")),
        ),
    ];
    if let Some(path) = candidates.iter().flatten().find(|path| path.is_file()) {
        return Some(path.clone());
    }
    if language != Language::Chinese {
        tracing::warn!(
            language = code,
            bundled = %root.join("data/generated").display(),
            "no glossary found for the learning language"
        );
    }
    None
}

/// 英→中释义表（英文候选右侧的中文）：装不上记日志返回 `None`。启动装配与下载后重装共用。
pub fn load_english_glossary(path: &Path) -> Option<Glossary> {
    match Glossary::from_path(Language::Chinese, path) {
        Ok(glossary) => {
            tracing::info!(glosses = glossary.len(), "英→中释义表已加载");
            Some(glossary)
        }
        Err(error) => {
            tracing::warn!(%error, "英→中释义表加载失败");
            None
        }
    }
}

/// 随包释义表叠上学习数据目录里的个人释义表（`user-glossary-<语言>.tsv`）。启动装配与热加载换语言共用。
pub(crate) fn load_glossary(
    language: Language,
    path: &Path,
    learning: Option<&Path>,
) -> Result<LayeredTranslator, ServerError> {
    let bundled = Glossary::from_path(language, path)?;
    let personal = match learning {
        Some(dir) => PersonalGlossary::open(
            language,
            dir.join(format!("user-glossary-{}.tsv", language.code())),
        ),
        None => PersonalGlossary::in_memory(language),
    };
    if !personal.is_empty() {
        tracing::info!(
            language = language.code(),
            entries = personal.len(),
            "个人释义表已加载"
        );
    }
    Ok(LayeredTranslator::new(bundled, personal))
}

/// 几张 emoji 表合成一张；坏的跳过。
fn load_emoji(paths: &[std::path::PathBuf]) -> Option<EmojiTable> {
    let mut merged: Option<EmojiTable> = None;
    for path in paths {
        match EmojiTable::from_path(path) {
            Ok(table) => match &mut merged {
                Some(all) => all.merge(table),
                None => merged = Some(table),
            },
            Err(error) => tracing::warn!(%error, path = %path.display(), "emoji 表加载失败，跳过"),
        }
    }
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_legacy_zhiyi_ngram_removes_stale_directory() {
        let root = std::env::temp_dir().join(format!(
            "qingjian-legacy-zhiyi-ngram-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let legacy = root.join(LEGACY_ZHIYI_NGRAM_DIR);
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("zh.ngram"), b"stale").unwrap();
        std::fs::write(legacy.join("zh.words.qj"), b"cache").unwrap();

        cleanup_legacy_zhiyi_ngram(&root);
        assert!(!legacy.exists());
        // 不存在时再次调用安全返回
        cleanup_legacy_zhiyi_ngram(&root);
        let _ = std::fs::remove_dir_all(&root);
    }
}
