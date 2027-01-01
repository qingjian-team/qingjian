//! 配置热加载：空闲时看 `config.toml` 的 mtime，改了就重读并应用（与 macOS 壳对齐）。
//! 便宜的设置无条件重设；云联想 / 释义表按配置变化重建，附加词库也检查文件增删与更新。热加载状态在 [`ConfigReload`]。

mod state;

#[cfg(test)]
mod tests;

use qingjian_render::ThemeLibrary;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use qingjian_core::{Engine, Language, NoGlossFiller, NoPredictor, NoTranslator};
use qingjian_platform::Config;
use qingjian_predict::{API_USAGE_FILE, CloudGlossFiller, CloudPredictor, PredictConfig};

pub(super) use self::state::ConfigReload;
pub use self::state::DataDirs;

/// 看配置文件 mtime 的最短间隔；工人循环空闲时按它等，重排的短节拍来得更勤时按这个节流。
pub(super) const CONFIG_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// 检查更新的结果文件名，在用户数据目录下（见 `qingjian-update::UpdateState`）。
const UPDATE_STATE_FILE: &str = "update.json";
use super::{Router, RouterConfig};
use crate::assembly;

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
}

/// 按 `[predict]` 接云联想与释义兜底；关着或缺密钥就退回本地实现。启动与热加载共用。
pub fn attach_cloud(engine: &mut Engine, predict: &PredictConfig, usage_path: Option<PathBuf>) {
    if !predict.enabled {
        tracing::info!("云联想未开启（[predict] enabled = false）");
        engine.set_predictor(Box::new(NoPredictor));
        engine.set_gloss_filler(Box::new(NoGlossFiller));
        return;
    }
    match CloudPredictor::new_with_usage(predict, usage_path.clone()) {
        Ok(predictor) => {
            engine.set_predictor(Box::new(predictor));
            tracing::info!(model = %predict.model, "云联想已接入");
        }
        Err(error) => {
            tracing::warn!(%error, "云联想接入失败（缺 API key？），退回本地候选");
            engine.set_predictor(Box::new(NoPredictor));
        }
    }
    if predict.enabled {
        match CloudGlossFiller::new_with_usage(predict, usage_path) {
            Ok(filler) => engine.set_gloss_filler(Box::new(filler)),
            Err(error) => {
                tracing::warn!(%error, "释义兜底未启用");
                engine.set_gloss_filler(Box::new(NoGlossFiller));
            }
        }
    } else {
        engine.set_gloss_filler(Box::new(NoGlossFiller));
    }
}

/// 学习语言变了就换释义表：关是不翻译；换语言重装随包 + 个人释义表，没有这门语言的表或装不上就保持原样。
/// 换成功（或关掉）返回 true。
fn swap_translator(
    engine: &mut Engine,
    language: Option<Language>,
    root: &Path,
    dirs: &DataDirs,
) -> bool {
    let Some(language) = language else {
        engine.set_translator(Box::new(NoTranslator));
        tracing::info!("学习语言已关，不显示译文");
        return true;
    };
    let Some(path) = assembly::glossary_file(root, dirs.downloads().as_deref(), language) else {
        tracing::warn!(
            language = language.code(),
            "没有这门语言的释义表，学习语言不变"
        );
        return false;
    };
    match assembly::load_glossary(language, &path, dirs.learning().as_deref()) {
        Ok(glossary) => {
            tracing::info!(language = language.code(), "释义表已切换");
            engine.set_translator(Box::new(glossary));
            true
        }
        Err(error) => {
            tracing::warn!(%error, "释义表加载失败，学习语言不变");
            false
        }
    }
}

impl Router {
    /// 检查更新查到了要提示的新版本（开关关着、本地开发包都不算）。
    pub(super) fn update_available(&self) -> bool {
        self.reload.as_ref().is_some_and(|reload| {
            reload
                .updates
                .as_ref()
                .is_some_and(|updates| updates.available(&reload.update).is_some())
        })
    }

    /// `config.toml` 路径；没开热加载（测试）时为 `None`。
    pub(super) fn config_path(&self) -> Option<&Path> {
        self.reload
            .as_ref()
            .map(|reload| reload.config_path.as_path())
    }

    /// 开启热加载：记下路径与当前已应用的 predict / dictionaries / aux_code / 学习语言，
    /// 以及启动用的那批数据目录。目录必须与启动同款语义（`dicts/` / `codes/`），
    /// 热加载才找得到文件。
    pub fn watch_config(
        &mut self,
        config: &Config,
        config_path: PathBuf,
        root: PathBuf,
        dirs: DataDirs,
    ) {
        let last_mtime = mtime(&config_path);
        let phrases_mtime = mtime(&qingjian_platform::phrases_path(&config_path));
        let blocked_mtime = mtime(&qingjian_platform::blocked_words_path(&config_path));
        let chinese_gloss_mtime = mtime(&qingjian_platform::chinese_gloss_path(&config_path));
        let code_files = dirs.code_snapshot();
        let code_word_files = dirs.code_word_snapshot();
        let dictionary_files = dirs.dict_snapshot();
        let glossary_files = dirs.glossary_snapshot();
        let updates = dirs.user.as_ref().map(|user| {
            qingjian_update::Checker::new(
                user.cache().join(UPDATE_STATE_FILE),
                env!("CARGO_PKG_VERSION"),
            )
        });
        self.reload = Some(ConfigReload {
            config_path,
            last_check: Instant::now(),
            root,
            dirs,
            code_files,
            code_word_files,
            last_mtime,
            phrases_mtime,
            blocked_mtime,
            chinese_gloss_mtime,
            applied_predict: config.predict.clone(),
            applied_dictionaries: config.dictionaries.clone(),
            applied_aux_code: config.aux_code.clone(),
            dictionary_files,
            glossary_files,
            applied_language: assembly::learning_language(config),
            update: config.update.clone(),
            updates,
        });
    }

    /// 空闲时调；一秒内只真正看一次。配置文件或用户 `codes/` 下的文件变了就重装；
    /// 解析失败保持原配置，mtime 照记（不每秒重试同一个坏文件）。
    pub fn poll_config_reload(&mut self) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        if reload.last_check.elapsed() < CONFIG_POLL_INTERVAL {
            return;
        }
        reload.last_check = Instant::now();
        self.engine.refresh_learning();
        if let Some(updates) = &reload.updates {
            updates.poll(&reload.update);
        }
        // 用户 `dicts/` 目录文件增删或更新：与配置改动无关，下一拍就生效
        let files = reload.dirs.dict_snapshot();
        if files != reload.dictionary_files {
            // 配置损坏也继续使用上次有效的词库开关；文件变化不触发配置重试。
            self.engine
                .set_extra_dictionaries(reload.load_dictionaries());
            // 这时的 reload 正在可变借用中，只清旧提示；新词库的提示由下一次查询重建。
            self.transpose_hint = None;
            reload.dictionary_files = files;
        }
        // 设置页下载装上（或更新了）释义表：英→中表与配置里的学习语言都按新文件重装
        let glossaries = reload.dirs.glossary_snapshot();
        if glossaries != reload.glossary_files {
            reload.glossary_files = glossaries;
            self.reload_glossaries();
        }
        // 用户主题文件改了：戳变了设置就不等，UI 线程重读主题当场换上（边改主题边看效果）
        if let Some(dir) = qingjian_platform::dirs::themes_dir() {
            let stamp = ThemeLibrary::stamp(&dir);
            if stamp != self.config.themes_stamp {
                self.config.themes_stamp = stamp;
                self.config.refresh_candidate_skin();
                self.candidates.configure(self.config.render_settings());
            }
        }
        let Some(reload) = &mut self.reload else {
            return;
        };
        let config_changed = {
            let current = mtime(&reload.config_path);
            let changed = current != reload.last_mtime;
            reload.last_mtime = current;
            changed
        };
        let phrases_changed = {
            let current = mtime(&qingjian_platform::phrases_path(&reload.config_path));
            let changed = current != reload.phrases_mtime;
            reload.phrases_mtime = current;
            changed
        };
        let blocked_changed = {
            let current = mtime(&qingjian_platform::blocked_words_path(&reload.config_path));
            let changed = current != reload.blocked_mtime;
            reload.blocked_mtime = current;
            changed
        };
        let chinese_gloss_changed = {
            let current = mtime(&qingjian_platform::chinese_gloss_path(&reload.config_path));
            let changed = current != reload.chinese_gloss_mtime;
            reload.chinese_gloss_mtime = current;
            changed
        };
        // 用户 `codes/` 或 `schemes/` 下的文件增删或更新（设置页刚导入 / 移除一张码表、改了辅码方案）：不必等配置改动，下一拍就生效
        let codes_changed = {
            let current = reload.dirs.code_snapshot();
            let changed = current != reload.code_files;
            reload.code_files = current;
            changed
        };
        let words_changed = {
            let current = reload.dirs.code_word_snapshot();
            let changed = current != reload.code_word_files;
            reload.code_word_files = current;
            changed
        };
        let path = reload.config_path.clone();
        if codes_changed {
            self.reload_aux_codes();
        }
        if chinese_gloss_changed {
            self.engine
                .set_chinese_glossary(qingjian_platform::load_chinese_glossary(&path));
            tracing::info!("chinese glossary reloaded");
        }
        if blocked_changed {
            self.engine
                .set_blocked_words(qingjian_platform::load_blocked_words(&path));
            self.refresh_transpose_hint();
            tracing::info!("blocked words reloaded");
        }
        self.reload_model_if_files_changed();
        if !config_changed {
            if phrases_changed {
                let phrases = qingjian_platform::load_phrases(&path);
                if let Err(error) = self.engine.set_custom_phrases(phrases) {
                    tracing::warn!(%error, "failed to reload custom phrases");
                } else {
                    tracing::info!("custom phrases reloaded");
                }
            }
            if words_changed && let Ok(config) = Config::load(&path) {
                self.reload_schemes(&config);
            }
            return;
        }
        match Config::load(&path) {
            Ok(config) => {
                self.apply_config(&config);
                tracing::info!("配置已热加载");
            }
            Err(error) => tracing::error!(%error, "配置热加载解析失败，保持原配置"),
        }
    }

    /// 下载的释义表变了：英→中表重装；学习语言按当前配置重新换一次表（之前缺表没换成的这次能换上）。
    fn reload_glossaries(&mut self) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        let downloads = reload.dirs.downloads();
        // 下载的删了、又没随包的：英文候选右侧留空
        let english =
            assembly::glossary_file(&reload.root, downloads.as_deref(), Language::Chinese)
                .and_then(|path| assembly::load_english_glossary(&path));
        match english {
            Some(glossary) => self.engine.set_english_translator(Box::new(glossary)),
            None => self.engine.set_english_translator(Box::new(NoTranslator)),
        }
        let language = match Config::load(&reload.config_path) {
            Ok(config) => assembly::learning_language(&config),
            Err(_) => reload.applied_language,
        };
        if swap_translator(&mut self.engine, language, &reload.root, &reload.dirs) {
            reload.applied_language = language;
        }
    }

    /// 应用新配置。学习语言变了换释义表（词汇等级表启动时已全装，不用换）。
    fn apply_config(&mut self, config: &Config) {
        crate::clipboard_process::sync(config.clipboard.enabled);
        self.engine.set_fuzzy(config.fuzzy.clone());
        self.engine.set_blocked_words(config.blocked_words.clone());
        // Windows 端此前漏装 custom_phrases（macOS 端 apply_config 有）；失败只记日志，保持原短语
        if let Err(error) = self
            .engine
            .set_custom_phrases(config.custom_phrases.clone())
        {
            tracing::warn!(%error, "自定义短语配置未应用，保持原短语");
        }
        // 拼音侧与形码侧一起装配（双拼 / 注音 / 混输都在里面）
        self.reload_schemes(config);
        self.engine.set_traditional(config.general.traditional());
        self.engine.set_learning(config.general.learning);
        self.engine
            .set_vocabulary_enabled(config.general.vocabulary);
        self.engine
            .set_auto_phrase(config.auto_phrase.enabled, config.auto_phrase.max_chars);
        self.engine.set_mode_keys(config.shortcut.mode);
        self.engine.set_aux_mode(config.general.aux_code_mode());
        self.engine
            .set_aux_code_key(config.general.aux_code_key(), config.general.page_keys());
        self.engine.set_aux_gather_key(
            config.general.aux_code_gather_key(),
            config.general.page_keys(),
        );
        self.engine
            .set_aux_keep_empty(config.general.aux_code_keep_empty);
        self.engine.set_aux_enabled(config.aux_code.enabled);
        self.engine.set_aux_show(config.general.aux_code_show);
        self.engine
            .set_aux_weighting(config.general.aux_code_weighting);
        self.engine.set_show_tones(config.general.show_tones);
        self.engine
            .set_u_mode_stroke_hint(config.general.u_mode_stroke_hint);
        self.engine
            .set_v_mode_clipboard_cb(config.general.v_mode_clipboard_cb);
        self.engine
            .set_calendar_shortcuts(config.general.calendar_shortcuts);
        self.engine
            .set_calendar_shortcuts_first(config.general.calendar_shortcuts_first);
        self.engine.set_chinese_first(config.general.chinese_first);
        self.engine
            .set_spelling_correction(config.general.spelling_correction);
        self.engine
            .set_misreading_correction(config.general.misreading_correction);
        self.engine
            .set_zero_initial_abbreviation(config.general.zero_initial_abbreviation);
        self.engine
            .set_emoji_limit(usize::from(config.general.emoji.get()));
        self.engine
            .set_kaomoji_limit(usize::from(config.general.kaomoji.get()));
        self.engine
            .set_symbol_limit(usize::from(config.general.symbols.get()));
        self.engine
            .set_english_in_chinese(config.general.english_in_chinese);
        self.engine
            .set_show_english_pronunciation(config.general.show_english_pronunciation);
        self.engine
            .set_english_max_in_chinese(config.general.english_max_in_chinese());
        self.engine
            .set_english_min_position(config.general.english_min_position());
        self.engine
            .set_shift_letter_compose(config.general.shift_letter.compose());
        self.engine.set_auto_space(config.general.auto_space);
        self.engine
            .set_half_width_symbols(&config.general.half_width_symbols);
        self.engine
            .set_half_width_period_after_digit(config.general.half_width_period_after_digit);
        self.engine.set_pair_punctuation(
            config.general.pair_punctuation,
            config.general.english_pair_punctuation,
        );
        self.engine
            .set_shuangpin_raw_preedit(config.general.shuangpin_raw_preedit);
        self.engine
            .set_shuangpin_raw_window(config.general.shuangpin_raw_window);
        self.engine
            .set_shuangpin_full_pinyin(config.general.shuangpin_full_pinyin);
        self.engine
            .set_shuangpin_abbreviation(config.general.shuangpin_abbreviation);
        self.engine
            .set_hold_selections(config.general.hold_selections);
        self.engine
            .set_context_memory(config.model.context_memory_seconds);
        let previous = self.config.render_settings();
        let next = RouterConfig::from(config);
        self.reload_mode(&next);
        let themes_stamp = self.config.themes_stamp;
        self.config = next;
        self.config.themes_stamp = themes_stamp;
        self.refresh_transpose_hint();
        // 两个展开开关都不生效了（排布切走 / 开关关掉）：展开着的矩阵收回去，等下一帧照单行画
        if !self.config.grid_keys() && !self.config.page_keys_expand() {
            self.collapse_grid();
        }
        let settings = self.config.render_settings();
        if settings != previous {
            self.candidates.configure(settings);
        }
        self.reconcile_status();
        self.apply_model_config(&config.model);

        let Some(reload) = &mut self.reload else {
            return;
        };
        reload.update = config.update.clone();
        if config.predict != reload.applied_predict {
            let usage_path = reload
                .dirs
                .user
                .as_ref()
                .map(|user| user.records().join(API_USAGE_FILE));
            attach_cloud(&mut self.engine, &config.predict, usage_path);
            reload.applied_predict = config.predict.clone();
        }
        let language = assembly::learning_language(config);
        if language != reload.applied_language
            && swap_translator(&mut self.engine, language, &reload.root, &reload.dirs)
        {
            reload.applied_language = language;
        }
        if config.dictionaries != reload.applied_dictionaries {
            reload.applied_dictionaries = config.dictionaries.clone();
            self.engine
                .set_extra_dictionaries(reload.load_dictionaries());
            self.engine.set_base_words(config.dictionaries.base);
            // 当前仍有 reload 的可变借用，清掉旧词库提示；下一次查询按新词库重算。
            self.transpose_hint = None;
        }
        if config.aux_code != reload.applied_aux_code {
            reload.applied_aux_code = config.aux_code.clone();
            self.reload_aux_codes();
        }
    }

    /// 按当前配置重装辅码码表：`codes/` 目录变了或 `[aux_code]` 变了都走这里。
    fn reload_aux_codes(&mut self) {
        let Some(reload) = &self.reload else {
            return;
        };
        let tables = reload.dirs.aux_sources().load(&reload.applied_aux_code);
        if let Some(reload) = &mut self.reload {
            reload.code_files = reload.dirs.code_snapshot();
        }
        tracing::info!(count = tables.len(), "辅码码表已重装");
        self.engine.set_aux_codes(tables);
    }
}

#[cfg(test)]
mod traditional_tests;
