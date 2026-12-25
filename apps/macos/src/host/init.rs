//! 启动：加载词库 / 语言模型 / 释义表 / 学习数据，建 Engine 与候选窗口，装进线程局部的 HOST。

use super::*;
use crate::candidates::MenuHandlers;
use qingjian_platform::pronunciations::{ENGLISH_PRONUNCIATIONS_FILE, load_english_pronunciations};

/// 加载数据并建立单例。必须在主线程、在 IMKServer 建立之前调用。版本显示在菜单末行与「关于」页。
pub fn init(mtm: MainThreadMarker, info: &BundleInfo) -> Result<(), HostError> {
    let version = info.version.as_str();
    if let Some(dirs) = paths::user_dirs() {
        dirs.prepare();
    }
    let settings = Settings::load();
    let started = std::time::Instant::now();
    // 打包过的 .qj 直接映射；没有就解析 TSV（样例词库）
    let dictionary = Dictionary::from_path(
        paths::resource("dict.qj").or_else(|_| paths::resource("dict.tsv"))?,
    )?;
    let dictionary_ms = started.elapsed().as_millis();
    let languages: Vec<Language> = GLOSSARY_LANGUAGES
        .into_iter()
        .filter(|language| glossary_path(*language).is_ok())
        .collect();
    // 写 off 就关；配置里的学习语言没有对应释义表时退回第一种有的，一种都没有也当关
    let general = &settings.config().general;
    let learning_language = if general.learning_language_off() {
        None
    } else {
        general
            .learning_language
            .parse::<Language>()
            .ok()
            .filter(|language| languages.contains(language))
            .or_else(|| languages.first().copied())
    };
    let glossary = learning_language.map(load_glossary).transpose()?;
    let learner = match paths::user_dirs() {
        Some(dirs) => load_learner(&dirs.learning()),
        None => FrequencyLearner::default(),
    };
    // 英文词表可选：没有就不出英文候选；随包的是 .qj，样例词库只有 TSV
    let english = paths::resource("english.qj")
        .or_else(|_| paths::resource("english.tsv"))
        .ok()
        .map(WordList::from_path)
        .transpose()?;
    let vietnamese_words = paths::resource("vietnamese.qj")
        .ok()
        .map(WordList::from_path)
        .transpose()?;
    let vietnamese_glossary = paths::resource("vietnamese-chinese.qj")
        .ok()
        .map(|path| {
            let bundled = Glossary::from_path(Language::Chinese, path)?;
            let personal = match paths::user_dirs() {
                Some(dirs) => PersonalGlossary::open(
                    Language::Chinese,
                    dirs.learning().join("user-glossary-input-vi-zh.tsv"),
                ),
                None => PersonalGlossary::in_memory(Language::Chinese),
            };
            Ok::<_, HostError>(LayeredTranslator::new(bundled, personal))
        })
        .transpose()?;
    tracing::info!(
        entries = dictionary.len(),
        glosses = glossary.as_ref().map_or(0, LayeredTranslator::len),
        english = english.as_ref().map_or(0, WordList::len),
        learned = learner.len(),
        dictionary_ms,
        "data loaded"
    );
    let mut engine = Engine::new(dictionary).with_learner(Box::new(learner));
    if let Some(glossary) = glossary {
        engine = engine.with_translator(Box::new(glossary));
    }
    // 输入统计（打了多少字）、生词本、面板用量记在 `records/`；没有数据目录就只在内存里数
    if let Some(dir) = paths::user_dirs().map(|dirs| dirs.records()) {
        // 词汇等级表（levels-en.tsv / levels-ja.tsv）随包可选：有就按级统计
        let mut vocabulary = VocabularyBook::open(dir.join(VOCABULARY_FILE));
        for language in GLOSSARY_LANGUAGES {
            let Ok(path) = paths::resource(&format!("levels-{}.tsv", language.code())) else {
                continue;
            };
            match LevelTable::from_path(&path) {
                Ok(table) => vocabulary = vocabulary.with_levels(language, table),
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "level table unreadable, vocabulary not graded")
                }
            }
        }
        engine = engine
            .with_usage_meter(Box::new(UsageStats::open(&dir)))
            .with_panel_history(Box::new(PanelUsage::open(&dir)))
            .with_vocabulary_tracker(Box::new(vocabulary));
    }
    // 附加词库：随包的领域词库 + 用户导入的、设置里下载的
    let custom_dicts = paths::dicts_dir();
    let downloaded_dicts = paths::downloaded_dicts_dir();
    let custom_dirs: Vec<&std::path::Path> = custom_dicts.iter().map(PathBuf::as_path).collect();
    let download_dirs: Vec<&std::path::Path> =
        downloaded_dicts.iter().map(PathBuf::as_path).collect();
    // 随包年号表（qingjian-dicts official/reigns）：启动时读一次，不热加载
    if let Ok(path) = paths::resource("reigns.tsv") {
        engine.load_reigns(&path);
    }
    // 随包常见错音纠错表（qingjian-dicts official/lexicon/zh/misreadings）：启动时读一次，不热加载
    if let Ok(path) = paths::resource("misreadings.tsv") {
        engine.load_misreadings(&path);
    }
    if let Some(dir) = paths::bundled_chars_dir() {
        engine.set_char_tables(dir);
    }
    engine.set_extra_dictionaries(extra_dictionaries::load(
        paths::bundled_dicts_dir().as_deref(),
        &custom_dirs,
        &download_dirs,
        &settings.config().dictionaries,
    ));
    engine.set_blocked_words(settings.config().dictionaries.blocked.clone());
    engine.set_base_words(settings.config().dictionaries.base);
    // 英文候选的中文释义（英→中）可选：没有这张表英文候选右侧就留空
    if let Some(glossary) = load_english_glossary() {
        engine = engine.with_english_translator(Box::new(glossary));
    }
    if let Some(words) = english {
        engine = engine.with_english(words);
    }
    // 音标表可选：没有就只是英文候选不显示音标
    if let Ok(path) = paths::resource(ENGLISH_PRONUNCIATIONS_FILE) {
        engine.set_english_pronunciations(load_english_pronunciations(&path));
    }
    if let Some(table) = load_emoji_tables(&["emoji-zh.tsv", "emoji-en.tsv"]) {
        tracing::info!(words = table.len(), "emoji table loaded");
        engine = engine.with_emoji(table);
    }
    // 语言模型可选：没有就退化成一元词频整句；随包「含章·章句」三元模型
    if let Ok(dir) = paths::resources_dir()
        && let Some(files) = LanguageModelFiles::find(&dir)
    {
        let model = files.load()?;
        let meta = model.metadata();
        tracing::info!(
            name = meta.map_or("raw", |m| m.name.as_str()),
            version = meta.map_or("raw", |m| m.version.as_str()),
            total_ms = started.elapsed().as_millis(),
            "trigram language model loaded"
        );
        engine.set_phrase_model(Some(std::sync::Arc::clone(&model) as _));
        engine = engine.with_language_model(Box::new(model));
    }
    let window = CandidateWindow::new(mtm);
    window.set_click_handler(Box::new(crate::imk::click));
    window.set_panel_mouse_handler(Box::new(crate::imk::panel_mouse));
    window.set_menu_handlers(MenuHandlers {
        items: Box::new(crate::imk::menu_items),
        pick: std::rc::Rc::new(crate::imk::menu_pick),
    });
    let mut indicator = ModeIndicator::new(mtm);
    let menu = InputMenu::new(mtm, version);
    indicator.set_menu(&menu.ns_menu());
    let preferences = PreferencesWindow::new(mtm, &languages, version, &info.build);
    let monitor = PredictMonitor::new(mtm);
    let watch = ConfigWatch::new(mtm);
    engine.set_rescoring_wake(Some(super::model::rescoring_wake()));
    let mode_switch = ModeSwitch::default();
    let osd = ModeOsd::new(mtm);
    HOST.with(|host| {
        *host.borrow_mut() = Some(Host {
            engine,
            window,
            indicator,
            menu,
            preferences,
            settings,
            watch,
            mode_switch,
            vietnamese: Default::default(),
            vietnamese_words,
            vietnamese_glossary,
            osd,
            on_screen_level: None,
            last_osd_english: None,
            last_osd_vietnamese: None,
            last_osd_caps: None,
            themes: qingjian_render::ThemeLibrary::load(paths::themes_dir().as_deref()),
            last_flush: std::time::Instant::now(),
            applied_predict: PredictConfig::default(),
            applied_dictionaries: DictionariesConfig::default(),
            applied_aux_code: None,
            applied_pair_punctuation: None,
            aux_files: Vec::new(),
            code_word_files: Vec::new(),
            dictionary_files: Vec::new(),
            glossary_files: glossary_files(),
            chinese_gloss_mtime: None,
            aux_code_show: false,
            dictionary_list: Vec::new(),
            learning_language,
            languages,
            version: version.to_owned(),
            build: info.build.clone(),
            page_size: 9,
            cloud_slots: 2,
            page_keys: qingjian_platform::DEFAULT_PAGE_KEYS,
            extra_page_keys: PageKeys::default(),
            punct_commits: false,
            scheme_slot: Default::default(),
            translation_keys: ShortcutConfig::default().translation_keys(),
            status: None,
            input_log_enabled: None,
            translate_keys: KeyCombo::TRANSLATE_DEFAULT,
            punctuation_keys: None,
            predict_keys: KeyCombo::PREDICT_DEFAULT,
            translate_panel_keys: KeyCombo::TRANSLATE_PANEL_DEFAULT,
            next_word_keys: Some(KeyCombo::NEXT_WORD_DEFAULT),
            syllable_jump: true,
            quick_select: QuickSelectKeys::default(),
            separator_key: Some(ShortcutConfig::SEPARATOR_DEFAULT),
            manual_prediction: None,
            candidate_translation: None,
            translation: None,
            notice: None,
            key_hint_mode: KeyHintMode::default(),
            key_hint: KeyHintState::default(),
            root_keyboard: None,
            preedit_mode: PreeditMode::default(),
            translation_pos: true,
            show_english_pronunciation: false,
            candidate_diff_highlight: true,
            layout: LayoutMode::default(),
            reverse_above: false,
            horizontal_grid: false,
            grid_page_keys: false,
            grid_page_keys_by_row: false,
            highlight_keys: HighlightKeys::default(),
            extra_candidate_navigation: false,
            english_candidates: true,
            text_replacements: Vec::new(),
            apps: AppsConfig::default(),
            monitor,
            cloud_test: None,
            cloud_test_monitor: CloudTestMonitor::new(mtm),
            rescore: RescoreMonitor::new(mtm),
            model_loader: None,
            applied_model: None,
            applied_model_stamp: Vec::new(),
            last_resolved_tier: None,
            _power_observer: PowerObserver::new(mtm),
            updates: paths::user_dirs().map(|dirs| {
                qingjian_update::Checker::new(dirs.cache().join(UPDATE_STATE_FILE), version)
            }),
            update_status: UpdateStatus::default(),
            session: Session::default(),
            trace: None,
            sentence: None,
            anchor: NSRect::ZERO,
        })
    });
    // 配置里的开关走和菜单 / 设置窗口 / 热加载同一条通路
    with(|host| host.apply_config(false));
    Ok(())
}

/// 读用户的学习数据。格式坏掉的行学习 crate 自己跳过；真读不了（权限、坏盘）就退回只在内存里学，
/// 输入法照常启动，也不会拿空表覆盖用户的文件。学习数据出问题不能让输入法起不来。
pub(super) fn load_learner(dir: &std::path::Path) -> FrequencyLearner {
    let path = dir.join("user.tsv");
    match FrequencyLearner::from_path(&path) {
        Ok(learner) => learner,
        Err(error) => {
            tracing::error!(path = %path.display(), %error, "学习数据读取失败，本次只在内存里学习");
            FrequencyLearner::default()
        }
    }
}

/// 读一本词库的显示信息；文件坏了标 `broken`。
pub(super) fn dictionary_info(
    stem: String,
    path: PathBuf,
    builtin: bool,
    enabled: bool,
) -> DictionaryInfo {
    match Dictionary::from_path(&path) {
        Ok(dictionary) => DictionaryInfo {
            name: dictionary
                .metadata()
                .map_or(stem.clone(), |m| m.name.clone()),
            entries: dictionary.len(),
            license: dictionary
                .metadata()
                .map_or(String::new(), |m| m.license.clone()),
            enabled,
            broken: false,
            stem,
            builtin,
            path,
        },
        Err(_) => DictionaryInfo {
            name: stem.clone(),
            entries: 0,
            license: String::new(),
            enabled,
            broken: true,
            stem,
            builtin,
            path,
        },
    }
}

/// 把 `stem` 加进（`present` 为真）或移出字符串列表；没变化返回 `None`。
pub(super) fn toggle_membership(
    mut list: Vec<String>,
    stem: &str,
    present: bool,
) -> Option<Vec<String>> {
    let has = list.iter().any(|d| d == stem);
    if present && !has {
        list.push(stem.to_owned());
    } else if !present && has {
        list.retain(|d| d != stem);
    } else {
        return None;
    }
    Some(list)
}

pub(super) fn string_array(items: &[String]) -> toml_edit::Array {
    items.iter().map(String::as_str).collect()
}

/// 把包里有的 emoji 表（中文、英文）合成一张；一张都没有返回 `None`，坏了的只记日志跳过。
pub(super) fn load_emoji_tables(names: &[&str]) -> Option<EmojiTable> {
    let mut merged: Option<EmojiTable> = None;
    for name in names {
        let Ok(path) = paths::resource(name) else {
            continue;
        };
        match EmojiTable::from_path(&path) {
            Ok(table) => match &mut merged {
                Some(all) => all.merge(table),
                None => merged = Some(table),
            },
            Err(error) => tracing::warn!(%error, name, "emoji 表加载失败，跳过"),
        }
    }
    merged
}

/// 设置页下载的（`downloads/glossaries/`）优先，其次随包的 `.qj`、`.tsv`。
pub(super) fn glossary_path(language: Language) -> Result<PathBuf, HostError> {
    if let Some(path) = paths::user_dirs()
        .map(|dirs| downloaded_glossary(&dirs.downloads(), language))
        .filter(|path| path.is_file())
    {
        return Ok(path);
    }
    paths::resource(&format!("glossary-{}.qj", language.code()))
        .or_else(|_| paths::resource(&format!("glossary-{}.tsv", language.code())))
}

/// 英→中释义表（英文候选右侧的中文）：没有这张表返回 `None`，坏了记日志也返回 `None`。
pub(super) fn load_english_glossary() -> Option<Glossary> {
    let path = glossary_path(Language::Chinese).ok()?;
    match Glossary::from_path(Language::Chinese, &path) {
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

/// `downloads/glossaries/` 的快照，只 stat；设置页下载装上新表后变。
pub(super) fn glossary_files() -> Vec<(PathBuf, Option<std::time::SystemTime>, u64)> {
    paths::user_dirs()
        .map(|dirs| extra_dictionaries::snapshot(&dirs.downloads().join(DOWNLOADED_DIR)))
        .unwrap_or_default()
}

/// 用户的附加词库目录：导入的（`custom/dicts/`）与设置里下载的（`downloads/dicts/`）。
pub(super) fn user_dict_dirs() -> Vec<PathBuf> {
    [paths::dicts_dir(), paths::downloaded_dicts_dir()]
        .into_iter()
        .flatten()
        .collect()
}

/// 随包释义表叠上用户目录的个人释义表（`user-glossary-<语言>.tsv`，释义兜底写入、可手改）。
pub(super) fn load_glossary(language: Language) -> Result<LayeredTranslator, HostError> {
    let bundled = Glossary::from_path(language, glossary_path(language)?)?;
    let personal = match paths::user_dirs() {
        Some(dirs) => PersonalGlossary::open(
            language,
            dirs.learning()
                .join(format!("user-glossary-{}.tsv", language.code())),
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
