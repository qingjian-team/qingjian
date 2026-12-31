//! 菜单与偏好设置窗口的动作：只改 config.toml（或触发一次性操作），改完由 apply_config 统一生效。

use super::diagnostics::{copy_to_pasteboard, open_with_system};
use super::*;
use crate::preferences::DEFAULT_FONT_LABEL;
use qingjian_core::TraditionalVariant;
use qingjian_platform::{FontSize, ShiftLetter, SwitchKey, code_schemes};

impl Host {
    /// 写短语前读取文件；外部规则有变化时同步列表并请用户重新确认。
    fn phrases_are_current(&mut self) -> bool {
        let Some(path) = self.settings.path() else {
            return false;
        };
        match qingjian_platform::Config::load(path) {
            Ok(latest) if latest.custom_phrases == self.settings.config().custom_phrases => true,
            Ok(_) => {
                self.settings.reload();
                self.apply_config(false);
                let message = "规则已在其他地方修改，请重新确认后操作。";
                self.preferences.set_phrase_error(message);
                self.preferences.set_status(message);
                false
            }
            Err(error) => {
                self.preferences.set_phrase_error(&error.to_string());
                self.preferences.set_status(&error.to_string());
                false
            }
        }
    }

    /// 表格中的启用开关只修改所选规则。
    pub fn set_phrase_enabled(&mut self, index: usize, enabled: bool) {
        if !self.phrases_are_current() {
            return;
        }
        let mut phrases = self.settings.config().custom_phrases.clone();
        let Some(phrase) = phrases.get_mut(index) else {
            return;
        };
        phrase.enabled = enabled;
        let Some(path) = self.settings.path() else {
            return;
        };
        let result = qingjian_platform::Config::set_custom_phrases(path, &phrases);
        self.settings.reload();
        self.apply_config(false);
        if let Err(error) = result {
            self.preferences.set_status(&error);
        }
    }

    /// 菜单动作。开关类先落盘再热加载，菜单勾选状态永远来自文件里的值。
    pub fn perform(&mut self, action: MenuAction) {
        tracing::info!(?action, "菜单");
        match action {
            MenuAction::ToggleCloud => {
                let on = !self.settings.config().predict.enabled;
                if self.settings.set_bool("predict", "enabled", on) {
                    self.apply_config(false);
                }
            }
            MenuAction::ToggleFuzzy(index) => {
                let name = FuzzyRules::NAMES[index];
                let on = !self.settings.config().fuzzy.is_on(name);
                if self.settings.set_bool("fuzzy", name, on) {
                    self.apply_config(false);
                }
            }
            MenuAction::OpenSettings => {
                if let Some(app) = settings_app() {
                    open_with_system(&[&app.to_string_lossy()]);
                } else {
                    tracing::warn!("包里没有设置程序，改开旧版偏好设置");
                    self.perform(MenuAction::OpenPreferences);
                }
            }
            MenuAction::OpenPreferences => {
                self.preferences.sync_usage(
                    &self.engine.usage_summary(),
                    &self.engine.vocabulary_summary(),
                    self.learning_language,
                );
                self.preferences.show();
            }
            MenuAction::OpenLogs => {
                if let Some(dir) = logging::log_dir() {
                    open_with_system(&[&dir.to_string_lossy()]);
                }
            }
            // 设置的「关于」页能直接下载安装
            MenuAction::OpenDownload => match settings_app() {
                Some(app) => {
                    open_with_system(&[&app.to_string_lossy(), "--args", "--page", "about"]);
                }
                None => open_with_system(&[qingjian_update::DOWNLOAD_URL]),
            },
            // 要当前会话的文本客户端，控制器在 menuAction: 里先接走了
            MenuAction::OpenSymbolPanel => {}
        }
    }

    /// 标点切换键：翻转中文模式的全半角标点，落盘后热加载。英文模式一律半角，调用方不在英文模式下调。
    pub fn toggle_punctuation(&mut self) {
        let full_width = !self.settings.config().general.full_width_punctuation;
        tracing::debug!(full_width, "切换全角标点");
        if self
            .settings
            .set_bool("general", "full_width_punctuation", full_width)
        {
            self.apply_config(false);
        }
    }

    /// 设置窗口里改了一个控件：写配置、热加载；写不成（非法组合、空文本）也要把控件同步回真实值。
    pub fn change_setting(&mut self, setting: Setting, value: SettingValue) {
        // 密钥值不进日志
        tracing::info!(?setting, "设置");
        let config = self.settings.config().clone();
        match (setting, value) {
            (Setting::NewPhrase, _) => {
                self.preferences.edit_phrase(&config, None);
                return;
            }
            (Setting::EditPhrase, _) => {
                if let Some(index) = self.preferences.selected_phrase() {
                    self.preferences.edit_phrase(&config, Some(index));
                }
                return;
            }
            (Setting::CancelPhraseEdit, _) => {
                self.preferences.close_phrase_editor();
                return;
            }

            (Setting::PhraseDraft, _) => return,
            (Setting::SelectPhrase, SettingValue::Index(index)) => {
                self.preferences.select_phrase(&config, index);
                return;
            }
            (Setting::SavePhrase | Setting::DeletePhrase, _) => {
                if !self.phrases_are_current() {
                    return;
                }
                let config = self.settings.config();
                let mut phrases = config.custom_phrases.clone();
                let mut saved_index = phrases.len();
                if setting == Setting::DeletePhrase {
                    let Some(index) = self.preferences.selected_phrase() else {
                        return;
                    };
                    if index >= phrases.len() {
                        return;
                    }
                    phrases.remove(index);
                } else {
                    let (index, draft) = match self.preferences.phrase_draft(config) {
                        Ok(value) => value,
                        Err(error) => {
                            self.preferences.set_phrase_error(&error);
                            self.preferences.set_status(&error);
                            return;
                        }
                    };
                    if let Some(index) = index {
                        let Some(phrase) = phrases.get_mut(index) else {
                            return;
                        };
                        *phrase = draft;
                        saved_index = index;
                    } else {
                        phrases.push(draft);
                    }
                }
                let Some(path) = self.settings.path() else {
                    return;
                };
                if let Err(error) = qingjian_platform::Config::set_custom_phrases(path, &phrases) {
                    self.preferences.set_phrase_error(&error);
                    self.preferences.set_status(&error);
                    return;
                }
                self.preferences.close_phrase_editor();
                self.settings.reload();
                self.apply_config(false);
                if setting == Setting::SavePhrase {
                    self.preferences
                        .select_phrase(self.settings.config(), saved_index + 1);
                }
                self.preferences.set_status("自定义短语已保存");
                return;
            }
            (Setting::FullWidthPunctuation, SettingValue::Index(index)) => {
                self.settings
                    .set_bool("general", "full_width_punctuation", index == 0);
            }
            (Setting::PunctCommits, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "punct_commits", on);
            }
            (Setting::LearningLanguage, SettingValue::Index(index)) => {
                // 菜单最后一项是「不显示译文」
                let code = self
                    .languages
                    .get(index)
                    .map_or(LEARNING_LANGUAGE_OFF, |language| language.code());
                self.settings
                    .set_value("general", "learning_language", code);
            }
            (Setting::PageSize, SettingValue::Index(index)) => {
                self.settings
                    .set_value("general", "page_size", index as i64 + 1);
            }
            (Setting::PageKeys, SettingValue::Index(index)) => {
                if let Some(pair) = PAGE_KEY_OPTIONS.get(index) {
                    self.settings.set_value("general", "page_keys", *pair);
                }
            }
            (Setting::Appearance, SettingValue::Index(index)) => {
                if let Some(appearance) = Appearance::ALL.get(index) {
                    self.settings
                        .set_value("general", "appearance", appearance.key());
                }
            }
            (Setting::Theme, SettingValue::Index(index)) => {
                // 与偏好设置里的列表同源：都是主题库（内置在前、用户主题按 id 排）
                self.themes.refresh();
                if let Some(theme) = self.themes.themes().get(index) {
                    let id = theme.id().to_owned();
                    self.settings.set_value("general", "theme", &id);
                }
            }
            (Setting::Renderer, SettingValue::Index(index)) => {
                if let Some(renderer) = CandidateRenderer::ALL.get(index) {
                    self.settings
                        .set_value("general", "renderer", renderer.key());
                }
            }
            (Setting::Font, SettingValue::Text(text)) => {
                let font = text.trim();
                let font = if font == DEFAULT_FONT_LABEL { "" } else { font };
                let theme_id = config.general.theme_id().to_owned();
                if !config.general.font.trim().is_empty() {
                    self.settings.set_value("general", "font", "");
                }
                self.settings.set_value("theme_fonts", &theme_id, font);
            }
            (Setting::Layout, SettingValue::Index(index)) => {
                if let Some(layout) = LayoutMode::ALL.get(index) {
                    self.settings.set_value("general", "layout", layout.key());
                }
            }
            (Setting::CandidateFontSize, SettingValue::Text(text)) => {
                self.set_font_size("candidate", &text, config.general.candidate_font_size);
            }
            (Setting::AnnotationFontSize, SettingValue::Text(text)) => {
                self.set_font_size("annotation", &text, config.general.annotation_font_size);
            }
            (Setting::ResetFontSizes, _) => {
                self.settings.set_value("general", "candidate_font_size", 0);
                self.settings
                    .set_value("general", "annotation_font_size", 0);
                self.settings
                    .set_value("general", "candidate_font_weight", 0);
                self.settings
                    .set_value("general", "annotation_font_weight", 0);
            }
            (Setting::Animations, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "animations", on);
            }
            (Setting::HorizontalGrid, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "horizontal_grid", on);
            }
            (Setting::Preedit, SettingValue::Index(index)) => {
                if let Some(mode) = PreeditMode::ALL.get(index) {
                    self.settings.set_value("general", "preedit", mode.key());
                }
            }
            (Setting::QuestionMark, SettingValue::Bool(on)) => {
                self.settings.set_bool("shortcut", "question_mark", on);
            }
            (Setting::ExpressionKey | Setting::QuestionKey, SettingValue::Index(index)) => {
                let key = if index == 0 {
                    Some(ModeKeys::DISABLED)
                } else {
                    ModeKeys::CANDIDATES.get(index - 1).copied()
                };
                if let Some(key) = key {
                    let mut keys = config.shortcut.mode.sanitized();
                    let name = if setting == Setting::ExpressionKey {
                        keys.expression = key;
                        "expression"
                    } else {
                        keys.question = key;
                        "question"
                    };
                    if keys.is_valid() {
                        self.settings
                            .set_value("shortcut", name, ModeKeys::key_string(key));
                    } else {
                        tracing::warn!("表达式键与问字键不能相同，未改");
                    }
                }
            }
            (
                Setting::TranslationKeys | Setting::TranslationSecondKeys,
                SettingValue::Text(text),
            ) => match text.parse::<Modifiers>() {
                Ok(chosen) => {
                    let (first, second) = config.shortcut.translation_keys();
                    let (name, other) = if setting == Setting::TranslationKeys {
                        ("translation", second)
                    } else {
                        ("translation_second", first)
                    };
                    if chosen == other {
                        tracing::warn!("两组译词快捷键不能相同，未改");
                    } else {
                        self.settings.set_value("shortcut", name, chosen.key());
                    }
                }
                Err(error) => tracing::warn!(%error, "修饰键组合不合法，未改"),
            },
            (Setting::TranslateSelectionKeys, SettingValue::Text(text)) => {
                match text.parse::<KeyCombo>() {
                    Ok(combo) => {
                        self.settings.set_value(
                            "shortcut",
                            "translate_selection",
                            combo.key_string(),
                        );
                    }
                    Err(error) => tracing::warn!(%error, "快捷键不合法，未改"),
                }
            }
            (Setting::ResetShortcuts, _) => {
                let defaults = ShortcutConfig::default();
                self.settings
                    .set_value("general", "page_keys", PAGE_KEY_OPTIONS[0]);
                self.settings.set_value(
                    "shortcut",
                    "expression",
                    ModeKeys::key_string(defaults.mode.expression),
                );
                self.settings.set_value(
                    "shortcut",
                    "question",
                    ModeKeys::key_string(defaults.mode.question),
                );
                self.settings
                    .set_bool("shortcut", "question_mark", defaults.mode.question_mark);
                self.settings
                    .set_value("shortcut", "translation", defaults.translation.key());
                self.settings.set_value(
                    "shortcut",
                    "translation_second",
                    defaults.translation_second.key(),
                );
                self.settings.set_value(
                    "shortcut",
                    "translate_selection",
                    defaults.translate_selection.key_string(),
                );
                let values: Vec<String> = defaults
                    .switch_mode
                    .config_values()
                    .into_iter()
                    .map(String::from)
                    .collect();
                self.settings.set_array("shortcut", "switch_mode", &values);
            }
            (Setting::DictionaryEnabled(index), SettingValue::Bool(on)) => {
                if let Some(info) = self.dictionary_list.get(index).cloned() {
                    if info.builtin {
                        self.set_domain_enabled(&info.stem, on);
                    } else {
                        self.set_dictionary_enabled(&info.stem, on);
                    }
                }
            }
            (Setting::DictionaryRemove(index), _) => {
                self.remove_dictionary(index);
                return;
            }
            (Setting::ImportDictionary, _) => {
                if let Some(path) = crate::preferences::choose_dictionary_file() {
                    self.import_dictionary(&path);
                }
                return;
            }
            (Setting::Fuzzy(index), SettingValue::Bool(on)) => {
                self.settings
                    .set_bool("fuzzy", FuzzyRules::NAMES[index], on);
            }
            (Setting::CloudEnabled, SettingValue::Bool(on)) => {
                self.settings.set_bool("predict", "enabled", on);
            }
            (Setting::LocalModelEnabled, SettingValue::Bool(on)) => {
                self.settings.set_bool("model", "enabled", on);
            }
            (Setting::UpdateCheck, SettingValue::Bool(on)) => {
                self.settings.set_bool("update", "check", on);
            }
            (Setting::UpdateChannel, SettingValue::Index(index)) => {
                if let Some(channel) = UpdateChannel::ALL.get(index) {
                    self.settings.set_value("update", "channel", channel.key());
                }
            }
            (Setting::CloudSlots, SettingValue::Index(index)) => {
                self.settings.set_value("predict", "slots", index as i64);
            }
            (Setting::EnglishCandidates, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "english_candidates", on);
            }
            (Setting::ChineseFirst, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "chinese_first", on);
            }
            (Setting::EnglishInChinese, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "english_in_chinese", on);
            }
            (Setting::Emoji, SettingValue::Index(index)) => {
                self.settings.set_value("general", "emoji", index as i64);
            }
            (Setting::Kaomoji, SettingValue::Index(index)) => {
                self.settings.set_value("general", "kaomoji", index as i64);
            }
            (Setting::Symbols, SettingValue::Index(index)) => {
                self.settings.set_value("general", "symbols", index as i64);
            }
            (Setting::AutoSpace, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "auto_space", on);
            }
            (Setting::ShiftLetter, SettingValue::Bool(on)) => {
                let mode = if on {
                    ShiftLetter::Compose
                } else {
                    ShiftLetter::Passthrough
                };
                self.settings
                    .set_value("general", "shift_letter", mode.key());
            }
            // 只动 shift，配置里若还勾着 control / ctrl+alt+space（Windows 用的）保持原样
            (Setting::SwitchModeShift, SettingValue::Bool(on)) => {
                let keys = config.shortcut.switch_mode.with(SwitchKey::Shift, on);
                let values: Vec<String> =
                    keys.config_values().into_iter().map(String::from).collect();
                self.settings.set_array("shortcut", "switch_mode", &values);
            }
            // 勾上写缺省白名单，去掉写 ["*"]（处处都给）；手改过的名单勾一下就回缺省
            (Setting::EnglishCandidatesOnlyInApps, SettingValue::Bool(on)) => {
                let apps: toml_edit::Array = if on {
                    DEFAULT_ENGLISH_CANDIDATES_ON.iter().copied().collect()
                } else {
                    ["*"].into_iter().collect()
                };
                self.settings
                    .set_value("apps", "english_candidates_on", apps);
            }
            // 弹出菜单按 Scheme::ALL 的顺序。写的是 [general] scheme（旧键 shuangpin 已并入它）：
            // 写旧键的话，配置里 scheme 的缺省值非空、解析时优先，用户选的方案会被静默忽略。
            (Setting::Scheme, SettingValue::Index(index)) => {
                let key = Scheme::ALL
                    .get(index)
                    .map_or(Scheme::Pinyin.key(), |scheme| scheme.key());
                self.settings.set_value("general", "scheme", key);
            }
            (Setting::ShuangpinRawPreedit, SettingValue::Bool(on)) => {
                self.settings
                    .set_bool("general", "shuangpin_raw_preedit", on);
            }
            // 五笔：勾上就是 86 版，取消就是关。与上面的拼音方案同时开着就是混输。
            (Setting::Wubi, SettingValue::Bool(on)) => {
                self.settings.set_value(
                    "general",
                    "code",
                    if on { code_schemes::WUBI86 } else { "off" },
                );
            }
            // 弹出菜单按 TraditionalVariant::ALL 的顺序，第 0 项是简体
            (Setting::Traditional, SettingValue::Index(index)) => {
                let key = TraditionalVariant::ALL
                    .get(index)
                    .unwrap_or(&TraditionalVariant::Off)
                    .key();
                self.settings
                    .set_value("general", "traditional_variant", key);
            }
            // 文本框失焦也会发 action：值没变就不写，免得每次切窗口都重写一遍配置
            (Setting::BaseUrl, SettingValue::Text(text)) => {
                let text = text.trim();
                if !text.is_empty() && text != config.predict.base_url {
                    self.settings.set_value("predict", "base_url", text);
                }
            }
            (Setting::Model, SettingValue::Text(text)) => {
                let text = text.trim();
                if !text.is_empty() && text != config.predict.model {
                    self.settings.set_value("predict", "model", text);
                }
            }
            (Setting::ApiKey, SettingValue::Text(text)) => {
                let text = text.trim();
                // 密码框看不见内容，粘贴多了（带上了终端提示符、命令）用户发现不了；这种值写进 .env 还会让整个文件解析失败
                if text.chars().any(|c| !c.is_ascii_graphic()) {
                    self.preferences.set_status(
                        "密钥没有保存：里面有空格或非英文字符，多半是粘贴时多带了别的内容",
                    );
                    return;
                }
                if text.is_empty() {
                    return;
                }
                if self.settings.set_env_var(&config.predict.api_key_env, text) {
                    // 密钥换了必须重建 Predictor
                    self.apply_config(true);
                    self.preferences.set_status("密钥已保存");
                } else {
                    self.preferences
                        .set_status("密钥没有保存：写不进配置目录的 .env，详情见日志");
                }
                return;
            }
            (Setting::TestCloud, _) => {
                self.start_cloud_test();
                return;
            }
            (Setting::OpenConfigFile, _) => {
                if let Some(path) = self.settings.path() {
                    open_with_system(&["-t", &path.to_string_lossy()]);
                }
                return;
            }
            (Setting::InputLog, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "input_log", on);
            }
            (Setting::Learning, SettingValue::Bool(on)) => {
                self.settings.set_bool("general", "learning", on);
            }
            (Setting::SystemTextReplacements, SettingValue::Bool(on)) => {
                self.settings
                    .set_bool("general", "system_text_replacements", on);
            }
            (Setting::ClearInputLog, _) => {
                self.clear_input_log();
                return;
            }
            (Setting::VerboseLog, SettingValue::Bool(on)) => {
                let level = if on { LogLevel::Debug } else { LogLevel::Info };
                self.settings.set_value("general", "log_level", level.key());
            }
            (Setting::CheckUpdateNow, _) => {
                if let Some(updates) = &self.updates {
                    updates.check_now(&self.settings.config().update);
                }
                self.sync_update();
                return;
            }
            (Setting::OpenDownload, _) => {
                open_with_system(&[qingjian_update::DOWNLOAD_URL]);
                return;
            }
            (Setting::OpenWebsite, _) => {
                open_with_system(&[crate::preferences::WEBSITE_URL]);
                return;
            }
            (Setting::OpenRepository, _) => {
                open_with_system(&[crate::preferences::REPOSITORY_URL]);
                return;
            }
            (Setting::OpenLogDirectory, _) => {
                if let Some(dir) = logging::log_dir() {
                    open_with_system(&[&dir.to_string_lossy()]);
                }
                return;
            }
            (Setting::CopyDiagnostics, _) => {
                copy_to_pasteboard(&self.diagnostics());
                self.preferences
                    .set_status("诊断信息已复制到剪贴板，粘贴给作者即可");
                return;
            }
            (Setting::ExportLogs, _) => {
                match logging::export_logs() {
                    Ok(zip) => {
                        open_with_system(&["-R", &zip.to_string_lossy()]);
                        self.preferences
                            .set_status("日志已打包到桌面，发给作者即可");
                    }
                    Err(error) => self
                        .preferences
                        .set_status(&format!("打包日志失败：{error}")),
                }
                return;
            }
            (setting, value) => tracing::warn!(?setting, ?value, "设置项与控件值不匹配"),
        }
        self.apply_config(false);
    }

    /// 字号文本框（`style` 是 `candidate` / `annotation`）：框里没设过时显示主题的字号，清空或填 0 回到主题的，不限范围；
    /// 填的不是数就不写（随后的同步把框里改回原值）。
    fn set_font_size(&mut self, style: &str, text: &str, current: FontSize) {
        let text = text.trim();
        let input = if text.is_empty() {
            None
        } else if let Ok(size) = text.parse::<f64>() {
            Some(size)
        } else {
            return;
        };
        let theme_id = self.settings.config().general.theme_id().to_owned();
        let theme_size = self.themes.resolve(&theme_id, false).theme_size(style);
        if let Some(size) = current.edited(input, theme_size) {
            self.settings
                .set_value("general", &format!("{style}_font_size"), size);
        }
    }
}

/// 随包的设置程序；直接跑二进制（不在 .app 里）或包里缺它时为 `None`。
fn settings_app() -> Option<std::path::PathBuf> {
    let bundle = objc2_foundation::NSBundle::mainBundle()
        .bundlePath()
        .to_string();
    let app = std::path::Path::new(&bundle).join("Contents/Applications/QingjianSettings.app");
    app.is_dir().then_some(app)
}
