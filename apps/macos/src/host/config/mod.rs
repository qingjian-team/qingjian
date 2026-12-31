//! 配置热加载：config.toml 改了就整份重新套用到 Engine 与窗口；激活期间的定时事务。

mod text_replacements;
mod watch;

pub(super) use text_replacements::TextReplacement;
pub(super) use watch::ConfigWatch;

use qingjian_platform::{Config, FontSlot};
use qingjian_render::{TextSizes, TextWeights, UserFonts};

use super::init::{glossary_files, glossary_path, load_english_glossary, load_glossary};
use super::*;

impl Host {
    /// 把当前配置推给 Engine 与界面：模糊音 / 模式键 / 翻页 / 外观直接设；学习语言变了换释义表；
    /// `[predict]` 变了（或 `force`）才重建 Predictor；最后刷新云朵标识、菜单勾选与设置窗口。
    pub fn apply_config(&mut self, force: bool) {
        let config = self.settings.config().clone();
        self.engine.set_fuzzy(config.fuzzy.clone());
        self.engine.set_traditional(config.general.traditional());
        self.engine
            .set_full_width_punctuation(config.general.full_width_punctuation);
        let pair = (
            config.general.pair_punctuation,
            config.general.english_pair_punctuation,
        );
        self.engine.set_pair_punctuation(pair.0, pair.1);
        // 只在运行中从关打开时申请辅助功能权限；启动时就开着（老配置文件里写着 true）不弹，没授权就只插左半边
        let newly_enabled = self
            .applied_pair_punctuation
            .is_some_and(|(prev_zh, _)| pair.0 && !prev_zh);
        self.applied_pair_punctuation = Some(pair);
        if newly_enabled {
            crate::imk::accessibility::request_if_missing();
        }
        self.apply_custom_phrases(&config);
        self.engine.set_blocked_words(config.blocked_words.clone());
        self.reload_chinese_glossary_if_changed(force);
        self.engine.set_mode_keys(config.shortcut.mode);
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
            .set_english_max_in_chinese(config.general.english_max_in_chinese());
        self.engine
            .set_english_min_position(config.general.english_min_position());
        self.engine.set_auto_space(config.general.auto_space);
        self.engine
            .set_half_width_symbols(&config.general.half_width_symbols);
        self.engine
            .set_half_width_period_after_digit(config.general.half_width_period_after_digit);
        self.engine
            .set_shift_letter_compose(config.general.shift_letter.compose());
        self.apply_scheme(&config);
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
            .set_calendar_shortcuts(config.general.calendar_shortcuts);
        self.engine
            .set_calendar_shortcuts_first(config.general.calendar_shortcuts_first);
        if force || self.applied_aux_code.as_ref() != Some(&config.aux_code) {
            self.reload_aux_codes();
        }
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
        self.engine.set_learning(config.general.learning);
        self.engine
            .set_vocabulary_enabled(config.general.vocabulary);
        self.engine
            .set_auto_phrase(config.auto_phrase.enabled, config.auto_phrase.max_chars);
        logging::set_level(config.general.log_level);
        self.translation_keys = config.shortcut.translation_keys();
        self.translate_keys = config.shortcut.translate_selection;
        // 中英切换键：macOS 只认单击 Shift（勾上后 Caps Lock 退化成只管大小写），其余勾选项不用但要说一声。
        // 关掉英文模式时 Shift 与 Caps Lock 两条路都不切；默认英文与按应用记忆只在勾了单击 Shift 时生效
        self.mode_switch.apply_policy(
            config.general.english_mode && config.shortcut.switch_mode.shift,
            !config.general.english_mode,
            config.general.default_english,
            config.general.remember_mode_per_app,
        );
        self.mode_switch.set_third_enabled(
            config.general.double_shift_input == qingjian_platform::ThirdInputMethod::Vietnamese,
        );
        if config.shortcut.switch_mode.control || config.shortcut.switch_mode.ctrl_alt_space {
            tracing::warn!(
                "macOS 只支持单击 Shift 作为中英切换键，配置文件里写的 control / ctrl+alt+space 已忽略"
            );
        }
        self.punctuation_keys = config.shortcut.toggle_punctuation;
        self.predict_keys = config.shortcut.predict;
        self.translate_panel_keys = config.shortcut.translate_panel;
        self.next_word_keys = config.shortcut.next_word_key();
        self.syllable_jump = config.shortcut.syllable_jump;
        self.quick_select = config.shortcut.quick_select_keys();
        self.separator_key = config.shortcut.separator_key();
        self.page_size = config.general.page_size();
        self.cloud_slots = config.predict.slots;
        self.page_keys = config.general.page_keys();
        self.extra_page_keys = config.shortcut.extra_page_keys;
        self.highlight_keys = config.shortcut.highlight_keys;
        self.extra_candidate_navigation = config.shortcut.extra_candidate_navigation;
        self.punct_commits = config.general.punct_commits;
        self.preedit_mode = config.general.preedit;
        self.translation_pos = config.general.translation_pos;
        // 音标既要壳知道（画的时候用淡色），也要引擎知道（候选的 reading 才有内容）；
        // 只设壳这边的话，开关打开后候选上什么都不会出现
        self.engine
            .set_show_english_pronunciation(config.general.show_english_pronunciation);
        self.show_english_pronunciation = config.general.show_english_pronunciation;
        self.candidate_diff_highlight = config.general.candidate_diff_highlight;
        self.english_candidates = config.general.english_candidates;
        self.apps = config.apps.clone();
        self.window.set_appearance(config.general.appearance());
        self.key_hint_mode = config.general.key_hint;
        self.window
            .set_key_hint_opacity(config.general.key_hint_opacity());
        self.window
            .set_key_hint_size(config.general.key_hint_size());
        self.window.set_layout(config.general.layout);
        self.reverse_above = config.general.vertical_reverse_above;
        self.window
            .set_reverse_above(config.general.vertical_reverse_above);
        if self.layout != config.general.layout
            || self.horizontal_grid != config.general.horizontal_grid
            || self.grid_page_keys != config.general.grid_page_keys
        {
            self.layout = config.general.layout;
            self.horizontal_grid = config.general.horizontal_grid;
            self.grid_page_keys = config.general.grid_page_keys;
            self.session.collapse();
        }
        self.grid_page_keys_by_row = config.general.grid_page_keys_by_row;
        self.window
            .set_font(config.active_font(FontSlot::Candidate));
        self.themes.refresh();
        self.window.set_render_theme(self.render_theme(&config));
        self.window.set_renderer(config.general.renderer);
        self.apply_learning_language(&config.general);
        if self.input_log_enabled != Some(config.general.input_log) {
            self.input_log_enabled = Some(config.general.input_log);
            self.open_input_log(config.general.input_log);
        }
        if force || config.predict != self.applied_predict {
            if config.predict.enabled {
                // 请求与 Token 记进统计页的云服务用量
                let usage = paths::user_dirs().map(|dirs| dirs.records().join(API_USAGE_FILE));
                // 没密钥等失败只记日志、退回不联想：输入优先于一切附加功能
                match CloudPredictor::new_with_usage(&config.predict, usage.clone()) {
                    Ok(predictor) => self.engine.set_predictor(Box::new(predictor)),
                    Err(error) => {
                        tracing::warn!(%error, "云联想未启用");
                        self.engine.set_predictor(Box::new(NoPredictor));
                    }
                }
                // 释义兜底随云联想一起开：释义表里没有的词上屏后问云端写进个人释义表
                match CloudGlossFiller::new_with_usage(&config.predict, usage) {
                    Ok(filler) => self.engine.set_gloss_filler(Box::new(filler)),
                    Err(error) => {
                        tracing::warn!(%error, "释义兜底未启用");
                        self.engine.set_gloss_filler(Box::new(NoGlossFiller));
                    }
                }
            } else {
                self.engine.set_predictor(Box::new(NoPredictor));
                self.engine.set_gloss_filler(Box::new(NoGlossFiller));
            }
            self.monitor.stop();
            self.sentence = None;
            self.applied_predict = config.predict.clone();
        }
        if force || config.dictionaries != self.applied_dictionaries {
            self.reload_dictionaries();
        }
        // 开关、选的模型、知意版本或模型目录文件快照变了就重载；档位、前文记多久当场改
        let model_stamp = active_model_stamp(&config.model);
        let same = self
            .applied_model
            .as_ref()
            .is_some_and(|model| model.loads_same_model(&config.model))
            && model_stamp == self.applied_model_stamp;
        if !same {
            self.unload_local_model();
            if config.model.enabled {
                self.load_local_model(&config.model);
            }
        }
        self.applied_model = Some(config.model.clone());
        self.applied_model_stamp = model_stamp;
        self.refresh_choice_tier();
        let cloud_active = self.engine.prediction_enabled();
        self.indicator.set_enabled(config.general.menubar_indicator);
        self.indicator.set_cloud(cloud_active);
        self.refresh_mode_ui();
        self.menu.sync(&config, cloud_active, self.settings.error());
        let key_present = config
            .predict
            .api_key
            .as_deref()
            .is_some_and(|key| !key.trim().is_empty())
            || std::env::var(&config.predict.api_key_env).is_ok_and(|key| !key.trim().is_empty());
        self.dictionary_list = self.dictionary_infos();
        self.preferences.sync(
            &config,
            key_present,
            self.settings.error(),
            &self.dictionary_list,
            &self.update_status,
        );
        self.sync_update();
        super::clipboard_process::sync(config.clipboard.enabled);
    }

    /// 配置文件里的自定义短语，`[general] system_text_replacements` 开着时再并上系统的文本替换，一起推给 Engine。
    fn apply_custom_phrases(&mut self, config: &qingjian_platform::Config) {
        let phrases = if config.general.system_text_replacements {
            qingjian_core::custom_phrase::merge_replacements(
                &config.custom_phrases,
                self.text_replacements
                    .iter()
                    .map(|(code, text)| (code.as_str(), text.as_str())),
            )
        } else {
            config.custom_phrases.clone()
        };
        if let Err(error) = self.engine.set_custom_phrases(phrases) {
            tracing::warn!(%error, "自定义短语配置未应用");
        }
    }

    /// 独立中文词条释义表 `chinese-gloss.tsv` 变化时热加载到引擎。
    fn reload_chinese_glossary_if_changed(&mut self, force: bool) {
        let Some(config_path) = self.settings.path().map(std::path::Path::to_path_buf) else {
            return;
        };
        let current = std::fs::metadata(qingjian_platform::chinese_gloss_path(&config_path))
            .and_then(|meta| meta.modified())
            .ok();
        if !force && current == self.chinese_gloss_mtime {
            return;
        }
        self.chinese_gloss_mtime = current;
        let glossary = qingjian_platform::load_chinese_glossary(&config_path);
        tracing::info!(count = glossary.len(), "chinese glossary loaded");
        self.engine.set_chinese_glossary(glossary);
    }

    /// 重读系统的文本替换（激活输入法时调，系统设置里改过就能跟上）；列表变了才重新套用短语。
    pub fn refresh_text_replacements(&mut self) {
        let latest = text_replacements::read_system();
        if latest == self.text_replacements {
            return;
        }
        tracing::info!(count = latest.len(), "系统文本替换已读取");
        self.text_replacements = latest;
        let config = self.settings.config().clone();
        if config.general.system_text_replacements {
            self.apply_custom_phrases(&config);
        }
    }

    /// 学习语言变了就换释义表，`off` 换成不翻译；文件缺失或坏了保持原样，只记日志。
    pub(super) fn apply_learning_language(&mut self, general: &GeneralConfig) {
        if general.learning_language_off() {
            if self.learning_language.take().is_some() {
                self.engine.set_translator(Box::new(NoTranslator));
                tracing::info!("学习语言已关，不显示译文");
            }
            return;
        }
        let code = general.learning_language.as_str();
        let Ok(language) = code.parse::<Language>() else {
            tracing::warn!(code, "不认识的学习语言，保持不变");
            return;
        };
        if self.learning_language == Some(language) {
            return;
        }
        match load_glossary(language) {
            Ok(glossary) => {
                tracing::info!(
                    language = language.code(),
                    glosses = glossary.len(),
                    "释义表已切换"
                );
                self.engine.set_translator(Box::new(glossary));
                self.learning_language = Some(language);
            }
            Err(error) => tracing::warn!(%error, "释义表加载失败，学习语言不变"),
        }
    }

    /// 配置文件被手改过就热加载；激活输入法时和监视定时器都会调。
    pub fn reload_config_if_changed(&mut self) {
        if self.settings.reload_if_changed() {
            self.apply_config(false);
        }
        self.reload_aux_codes_if_changed();
        self.reload_chinese_glossary_if_changed(false);
        self.engine.refresh_learning();
        if code_word_files() != self.code_word_files {
            let config = self.settings.config().clone();
            self.apply_scheme(&config);
        }
        if super::dictionaries::dictionary_files() != self.dictionary_files {
            self.reload_dictionaries();
        }
        let glossaries = glossary_files();
        if glossaries != self.glossary_files {
            self.glossary_files = glossaries;
            self.reload_glossaries();
        }
        let model_config = self.settings.config().model.clone();
        let model_stamp = active_model_stamp(&model_config);
        if model_stamp != self.applied_model_stamp {
            self.unload_local_model();
            self.applied_model_stamp = model_stamp;
            if model_config.enabled {
                self.load_local_model(&model_config);
            }
        }
    }

    /// 下载装上（或更新了）释义表：重算有表的学习语言，英→中表与当前学习语言的表都重装。
    fn reload_glossaries(&mut self) {
        self.languages = GLOSSARY_LANGUAGES
            .into_iter()
            .filter(|language| glossary_path(*language).is_ok())
            .collect();
        // 下载的删了、又没随包的：英文候选右侧留空
        match load_english_glossary() {
            Some(glossary) => self.engine.set_english_translator(Box::new(glossary)),
            None => self.engine.set_english_translator(Box::new(NoTranslator)),
        }
        self.learning_language = None;
        let general = self.settings.config().general.clone();
        self.apply_learning_language(&general);
    }

    /// 配置里选的主题，盖上设置里的字号、字重与动画开关。
    fn render_theme(&self, config: &Config) -> qingjian_render::Theme {
        build_render_theme(&self.themes, config)
    }

    /// 激活期间的定时器每秒调一次：看配置文件与主题目录，再看学习数据要不要落盘。
    pub fn tick(&mut self) {
        self.reload_config_if_changed();
        // 用户主题目录里的 theme.json 改了就重读，当前主题当场换上（边改主题边看效果）
        if self.themes.refresh() {
            let config = self.settings.config().clone();
            tracing::info!(
                id = config.general.theme_id(),
                "theme directory changed, reloaded"
            );
            self.window.set_render_theme(self.render_theme(&config));
        }
        let learned = self.engine.poll_glosses();
        if learned > 0 {
            tracing::info!(learned, "gloss fallback wrote personal glossary entries");
        }
        self.engine.flush_learning_when_due();
        if let Some(updates) = &self.updates {
            updates.poll(&self.settings.config().update);
        }
        self.sync_update();
    }

    /// 检查更新的状态变了就刷菜单里的「有新版本」与「关于」页；没变什么都不做。
    pub fn sync_update(&mut self) {
        let Some(updates) = &self.updates else {
            return;
        };
        let config = self.settings.config();
        let status = UpdateStatus {
            available: updates.available(&config.update).map(|found| found.version),
            // 「关于」页显示手动检查的结果，不看自动检查开关。
            found: updates
                .available_manual(&config.update)
                .map(|found| found.version),
            checking: updates.checking(),
            checked: updates.checked_at() > 0,
            dev_build: updates.is_dev_build(),
        };
        if status != self.update_status {
            self.menu.sync_update(status.available.as_deref());
            self.preferences.sync_update(config, &status);
            self.update_status = status;
        }
    }

    /// 按配置的两条轴装配引擎：拼音侧（全拼 / 双拼 / 注音 / 关）与形码侧（随包或用户方案），
    /// 找法、退回拼音与「没变不重读」见 [`qingjian_platform::SchemeSlot`]。
    fn apply_scheme(&mut self, config: &Config) {
        self.scheme_slot.apply(
            &mut self.engine,
            config,
            paths::custom_dir().as_deref(),
            paths::bundled_schemes_dir().as_deref(),
        );
        self.code_word_files = code_word_files();
    }
}

/// 用户 `custom/code_dicts/` 的快照，只 stat。
fn code_word_files() -> Vec<(std::path::PathBuf, Option<std::time::SystemTime>, u64)> {
    paths::custom_dir()
        .map(|dir| {
            let dir = qingjian_platform::code_schemes::user_words_dir(&dir);
            qingjian_platform::code_schemes::words_snapshot(&dir)
        })
        .unwrap_or_default()
}

/// 当前启用模型目录的一级文件快照，用于识别原地更新或补齐模型文件。
fn active_model_stamp(
    model: &qingjian_platform::LocalModelConfig,
) -> qingjian_platform::ModelFilesStamp {
    if !model.enabled {
        return Vec::new();
    }
    match model.name {
        qingjian_platform::LocalModel::Zhiyi => paths::zhiyi_model_dir(model)
            .map(|dir| qingjian_platform::model_dir_stamp(&dir))
            .unwrap_or_default(),
        qingjian_platform::LocalModel::Tongbian => paths::p2c_model_path()
            .map(|path| qingjian_platform::model_dir_stamp(&path))
            .unwrap_or_default(),
    }
}

/// 按配置拼出渲染器主题：主题库里的基础主题叠加设置里的字号、字重、用户字体与动画开关。
fn build_render_theme(
    themes: &qingjian_render::ThemeLibrary,
    config: &Config,
) -> qingjian_render::Theme {
    let general = &config.general;
    let sizes = TextSizes {
        candidate: general.candidate_font_size.get(),
        preedit: general.preedit_font_size.get(),
        annotation: general.annotation_font_size.get(),
        index: general.index_font_size.get(),
    };
    themes
        .resolve(general.theme_id(), false)
        .with_text_sizes(sizes)
        .with_text_weights(TextWeights {
            candidate: general.candidate_font_weight(),
            preedit: general.preedit_font_weight(),
            annotation: general.annotation_font_weight(),
            index: general.index_font_weight(),
        })
        .with_user_fonts(UserFonts {
            candidate: config.active_font(FontSlot::Candidate).to_owned(),
            candidate_latin: config.active_font(FontSlot::CandidateLatin).to_owned(),
            preedit: config.active_font(FontSlot::Preedit).to_owned(),
            annotation: config.active_font(FontSlot::Annotation).to_owned(),
            annotation_latin: config.active_font(FontSlot::AnnotationLatin).to_owned(),
            index: config.active_font(FontSlot::Index).to_owned(),
        })
        .with_animations(general.animations)
}

#[cfg(test)]
mod tests {
    use super::build_render_theme;
    use qingjian_platform::Config;
    use qingjian_render::{FontLibrary, Frame, Layout, Renderer, Row, ThemeLibrary};

    #[test]
    fn render_theme_applies_candidate_font_weight() {
        let Ok(library) = FontLibrary::system("zh-CN") else {
            return;
        };
        let themes = ThemeLibrary::load(None);
        let frame = Frame {
            rows: vec![Row::plain(0, "青简输入法")],
            highlighted: Some(0),
            ..Frame::default()
        };

        let mut regular_cfg = Config::default();
        regular_cfg.general.candidate_font_weight = 400;
        let mut bold_cfg = Config::default();
        bold_cfg.general.candidate_font_weight = 600;

        let mut renderer = Renderer::new(library);
        let regular = renderer
            .render(
                &frame,
                Layout::Horizontal,
                &build_render_theme(&themes, &regular_cfg),
                2.0,
            )
            .unwrap();
        let bold = renderer
            .render(
                &frame,
                Layout::Horizontal,
                &build_render_theme(&themes, &bold_cfg),
                2.0,
            )
            .unwrap();
        assert_ne!(
            regular.pixmap.data(),
            bold.pixmap.data(),
            "changing general.candidate_font_weight must change rendered macOS candidates"
        );
    }
}
