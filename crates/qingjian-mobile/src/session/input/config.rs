//! 会话设置：输入上下文、方案与选项，词库、释义表与通讯录的挂载与同步。

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Arc;

use qingjian_core::nine_key::Keypad;
use qingjian_core::{
    CodeScheme, GlossFiller, Language, NoTranslator, Predictor, ShuangpinLayout, ShuangpinScheme,
    SurroundingText, TraditionalVariant,
};
use qingjian_dictionary::{CodeTable, Dictionary, GENERAL_DICTIONARY, select_extra_dictionaries};
use qingjian_learning::PhraseBook;
use qingjian_translate::{Glossary, LayeredTranslator, PersonalGlossary, downloaded_glossary};

use crate::layout::KeyboardMode;
use crate::session::assembly::MountedFile;
use crate::session::assembly::WUBI_LOG_KEY;
use crate::session::assembly::WUBI_TABLE_FILE;
use crate::session::assembly::list_qj_files;
use crate::session::assembly::mounted_sig;
use crate::session::assembly::packed_or_tsv;
use crate::session::input::InputSession;
use crate::session::{MobileOptions, ShellCommand};

impl InputSession {
    /// 配置当前输入框上下文（直通 / 网址半角标点 / 隐私不学习）。
    pub fn set_input_context(
        &mut self,
        direct_input: bool,
        plain_punctuation: bool,
        private_input: bool,
    ) {
        self.direct_input = direct_input;
        self.plain_punctuation = plain_punctuation;
        self.private_input = private_input;
        self.engine.set_private(private_input);
    }

    /// 接入或断开云联想预测器（由平台壳如 Android `qingjian-predict` 注入）。
    pub fn set_predictor(&mut self, predictor: Box<dyn Predictor>) {
        self.engine.set_predictor(predictor);
    }

    /// 接入或断开云端释义兜底（由平台壳注入）。
    pub fn set_gloss_filler(&mut self, filler: Box<dyn GlossFiller>) {
        self.engine.set_gloss_filler(filler);
    }

    /// 工具框打开时暂停输入统计与云联想，关闭时恢复。
    pub fn set_metered(&mut self, metered: bool) {
        self.engine.set_metered(metered);
        self.tools_open = !metered;
    }

    /// 更新当前组句的光标前后文（云联想用）。
    /// 上下文未变化时不重复请求；问字模式不依赖应用前后文，避免 `setMarkedText` 引发的 `textDidChange` 顶掉在途问字请求。
    pub fn set_surrounding(&mut self, before: String, after: String) {
        let next = SurroundingText { before, after };
        if self.surrounding.as_ref() == Some(&next) {
            return;
        }
        self.surrounding = Some(next);
        if !self.engine.composition().is_empty() && !self.engine.question_mode() {
            self.request_prediction();
        }
    }

    /// 切换输入布局对应的底层引擎方案（全键盘 / 九宫格 / 十四键 / 双拼 / 五笔 / 注音）；
    /// 组句中的输入先原样上屏。
    pub fn apply_mode(&mut self, mode: KeyboardMode) -> Option<ShellCommand> {
        if mode.is_temporary() || self.active_mode == mode {
            return None;
        }
        self.active_mode = mode;
        let raw = self.engine.take_raw();
        self.sync_scheme_to_engine();
        self.refresh();
        (!raw.is_empty()).then_some(ShellCommand::CommitText(raw))
    }

    /// 按方案 id 解析双拼键位表：先匹配内置九套，再扫描 `user_dir/schemes/<id>` 与随包 `schemes/`，找不到退回小鹤。
    pub fn resolve_shuangpin_layout(&self, id: &str) -> Arc<ShuangpinLayout> {
        let trimmed = id.trim();
        if let Ok(builtin) = ShuangpinScheme::from_str(trimmed) {
            return Arc::new(builtin.layout().clone());
        }
        let bundled = self
            .data_dir
            .as_deref()
            .map(|dir| dir.join(qingjian_schemes::DIR));
        if let Some(entry) =
            qingjian_schemes::shuangpin::find(trimmed, self.user_dir.as_deref(), bundled.as_deref())
        {
            return entry.layout;
        }
        if !trimmed.is_empty() {
            tracing::warn!(
                id = trimmed,
                "custom shuangpin scheme unavailable, falling back to xiaohe"
            );
        }
        Arc::new(ShuangpinScheme::Xiaohe.layout().clone())
    }

    /// 配置双拼键位表与原始 preedit 显示；若当前正处于双拼模式则立即切换引擎方案。
    pub fn set_shuangpin(
        &mut self,
        layout: Arc<ShuangpinLayout>,
        raw_preedit: bool,
    ) -> Option<ShellCommand> {
        if self.shuangpin_layout == layout && self.shuangpin_raw_preedit == raw_preedit {
            return None;
        }
        self.shuangpin_layout = layout;
        self.shuangpin_raw_preedit = raw_preedit;
        if self.active_mode != KeyboardMode::Shuangpin {
            return None;
        }
        let raw = self.engine.take_raw();
        self.sync_scheme_to_engine();
        self.refresh();
        (!raw.is_empty()).then_some(ShellCommand::CommitText(raw))
    }

    /// 配置形码方案、混输与空码清屏；若当前正处于形码模式则立即刷新码表配置。
    pub fn set_code_scheme(
        &mut self,
        scheme_id: &str,
        mixed: bool,
        clear_on_empty: bool,
    ) -> Option<ShellCommand> {
        let next_id = match scheme_id.trim() {
            "" => qingjian_schemes::WUBI86,
            id => id,
        };
        let next_sig = self.code_scheme_sig(next_id);
        if self.code_scheme_id == next_id
            && self.wubi_mixed == mixed
            && self.wubi_clear_on_empty == clear_on_empty
            && self.code_table_sig == next_sig
        {
            return None;
        }
        self.code_scheme_id = next_id.to_owned();
        self.wubi_mixed = mixed;
        self.wubi_clear_on_empty = clear_on_empty;
        if self.active_mode != KeyboardMode::Wubi {
            self.code_table_sig = None;
            return None;
        }
        let raw = self.engine.take_raw();
        self.sync_scheme_to_engine();
        self.refresh();
        (!raw.is_empty()).then_some(ShellCommand::CommitText(raw))
    }

    /// 配置当前形码方案的混输与空码清屏（保持已选方案 id 不变）。
    pub fn set_wubi(&mut self, mixed: bool, clear_on_empty: bool) -> Option<ShellCommand> {
        let id = self.code_scheme_id.clone();
        self.set_code_scheme(&id, mixed, clear_on_empty)
    }

    /// 设置英文模式下是否启用英文组句候选。
    pub fn set_english_candidates(&mut self, enabled: bool) {
        self.english_candidates = enabled;
    }

    /// 一次性同步宿主设置（模糊音、全半角、中英混输、学习语言释义表、繁体字形、学习开关等）。
    pub fn set_options(&mut self, options: &MobileOptions) {
        self.engine.set_fuzzy(options.fuzzy_rules());
        self.engine
            .set_full_width_punctuation(options.full_width_punctuation);
        self.engine
            .set_half_width_period_after_digit(options.half_width_period_after_digit);
        self.engine
            .set_pair_punctuation(options.pair_punctuation, options.english_pair_punctuation);
        self.engine
            .set_english_in_chinese(options.english_in_chinese);
        self.engine
            .set_english_max_in_chinese(options.english_max_in_chinese);
        self.engine
            .set_english_min_position(options.english_min_position);
        self.engine.set_chinese_first(options.chinese_first);
        self.set_learning_language(options.learning_language());
        self.engine.set_learning(options.learning);
        self.engine.set_vocabulary_enabled(options.vocabulary);
        self.engine
            .set_auto_phrase(options.auto_phrase, options.auto_phrase_max_chars);
        self.engine.set_hold_selections(options.hold_selections);
        self.engine.set_emoji_limit(usize::from(options.emoji));
        self.engine.set_kaomoji_limit(usize::from(options.kaomoji));
        self.engine.set_symbol_limit(usize::from(options.symbols));
        self.engine
            .set_spelling_correction(options.spelling_correction);
        self.engine
            .set_misreading_correction(options.misreading_correction);
        self.engine
            .set_zero_initial_abbreviation(options.zero_initial_abbreviation);
        self.follow_ups_enabled = options.follow_ups;
        self.candidate_diff_highlight = options.candidate_diff_highlight;
        self.traditional_variant = options.traditional_variant();
        if self.traditional {
            self.engine.set_traditional(self.traditional_variant);
        }
        self.sync_dictionaries(options);
        self.refresh();
    }

    /// 切换繁体输出（按 `traditional_variant` 地区字形转换）。
    pub fn set_traditional(&mut self, enabled: bool) {
        if self.traditional == enabled {
            return;
        }
        self.traditional = enabled;
        self.engine.set_traditional(if enabled {
            self.traditional_variant
        } else {
            TraditionalVariant::Off
        });
        self.refresh();
    }

    pub(in crate::session::input) fn sync_scheme_to_engine(&mut self) {
        self.engine.set_nine_key(false);
        self.engine.set_zhuyin_mode(false);
        self.engine.set_stroke_mode(false);
        self.engine.set_shuangpin(None);
        self.engine.set_code_scheme(None);
        self.engine.set_phonetic(true);

        match self.active_mode {
            KeyboardMode::Qwerty | KeyboardMode::Numeric | KeyboardMode::Symbols => {}
            KeyboardMode::NineKey => {
                self.engine.set_nine_key(true);
                self.engine.set_keypad(Keypad::Nine);
            }
            KeyboardMode::FourteenKey => {
                self.engine.set_nine_key(true);
                self.engine.set_keypad(Keypad::Fourteen);
            }
            KeyboardMode::Shuangpin => {
                self.engine
                    .set_shuangpin_layout(Some(Arc::clone(&self.shuangpin_layout)));
                self.engine
                    .set_shuangpin_raw_preedit(self.shuangpin_raw_preedit);
            }
            KeyboardMode::Wubi => {
                let (scheme, sig) = self.load_active_code_scheme();
                self.code_table_sig = sig;
                self.engine
                    .set_phonetic(scheme.is_none() || self.wubi_mixed);
                self.engine.set_code_scheme(scheme);
            }
            KeyboardMode::Zhuyin => {
                self.engine.set_zhuyin_mode(true);
            }
            KeyboardMode::Stroke => {
                self.engine.set_stroke_mode(true);
            }
        }
    }

    fn code_scheme_sig(&self, id: &str) -> Option<MountedFile> {
        let bundled_schemes = self
            .data_dir
            .as_deref()
            .map(|dir| dir.join(qingjian_schemes::DIR));
        if let Some(entry) =
            qingjian_schemes::code::find(id, self.user_dir.as_deref(), bundled_schemes.as_deref())
        {
            return Some(mounted_sig(entry.table));
        }
        self.data_dir
            .as_ref()
            .map(|d| d.join(WUBI_TABLE_FILE))
            .filter(|p| p.is_file())
            .map(mounted_sig)
    }

    fn load_active_code_scheme(&self) -> (Option<CodeScheme>, Option<MountedFile>) {
        let bundled_schemes = self
            .data_dir
            .as_deref()
            .map(|dir| dir.join(qingjian_schemes::DIR));
        if let Some(mut entry) = qingjian_schemes::code::find(
            &self.code_scheme_id,
            self.user_dir.as_deref(),
            bundled_schemes.as_deref(),
        ) {
            entry.clear_on_empty = self.wubi_clear_on_empty;
            let sig = mounted_sig(entry.table.clone());
            match entry.load() {
                Ok(scheme) => return (Some(scheme), Some(sig)),
                Err(error) => {
                    tracing::error!(
                        %error,
                        id = %entry.id,
                        path = %entry.table.display(),
                        "code scheme table failed to load"
                    );
                }
            }
        } else if self.code_scheme_id != qingjian_schemes::WUBI86 {
            tracing::warn!(
                id = %self.code_scheme_id,
                "custom code scheme unavailable, falling back to wubi86"
            );
        }
        let table_path = self.data_dir.as_ref().map(|d| d.join(WUBI_TABLE_FILE));
        let Some(path) = table_path.filter(|p| p.is_file()) else {
            return (None, None);
        };
        let sig = mounted_sig(path.clone());
        let scheme = CodeTable::from_path(&path)
            .inspect_err(|error| {
                tracing::error!(%error, path = %path.display(), "wubi table failed to load, falling back to pinyin");
            })
            .ok()
            .map(|table| {
                let mut code = CodeScheme::new(WUBI_LOG_KEY, table);
                code.wubi_phrases = true;
                code.clear_on_empty = self.wubi_clear_on_empty;
                code
            });
        (scheme, Some(sig))
    }

    pub(in crate::session::input) fn sync_dictionaries(&mut self, options: &MobileOptions) {
        let Some(data_dir) = &self.data_dir else {
            return;
        };
        let bundled = list_qj_files(&data_dir.join("dicts"));
        let (custom, downloads) = self
            .user_dir
            .as_ref()
            .map(|user_dir| {
                (
                    list_qj_files(&user_dir.join("dicts")),
                    list_qj_files(&user_dir.join("downloads").join("dicts")),
                )
            })
            .unwrap_or_default();
        let selected = select_extra_dictionaries(
            bundled,
            downloads,
            custom,
            |id| !options.disabled_dictionaries.iter().any(|d| d == id),
            |id| options.domains.iter().any(|d| d == id),
        );
        let wanted: Vec<MountedFile> = selected
            .into_iter()
            .map(|item| mounted_sig(item.path))
            .collect();
        self.engine.set_blocked_words(
            options
                .blocked
                .iter()
                .filter_map(|word| qingjian_core::BlockedWord::containing(word))
                .collect(),
        );
        if wanted == self.dictionaries {
            return;
        }
        let loaded: Vec<Dictionary> = wanted
            .iter()
            .filter_map(|(path, ..)| {
                let mut dict = Dictionary::from_path(path)
                    .inspect_err(|error| {
                        tracing::warn!(%error, file = %path.display(), "extra dictionary failed to load, skipping");
                    })
                    .ok()?;
                let general = path.file_stem().is_some_and(|s| s == GENERAL_DICTIONARY);
                dict.set_secondary(general);
                Some(dict)
            })
            .collect();
        tracing::info!(count = loaded.len(), "extra dictionaries attached");
        self.engine.set_extra_dictionaries(loaded);
        self.dictionaries = wanted;
    }

    pub(in crate::session::input) fn set_learning_language(&mut self, language: Option<Language>) {
        let current = Some(self.engine.learning_language()).filter(|l| *l != Language::Chinese);
        let next_sig = language.and_then(|lang| self.find_glossary(lang).map(mounted_sig));
        if current == language && next_sig == self.glossary_sig {
            return;
        }
        let translator: Box<dyn qingjian_core::Translator> = match language {
            None => Box::new(NoTranslator),
            Some(lang) => {
                let Some((path, ..)) = next_sig.as_ref() else {
                    return;
                };
                match Glossary::from_path(lang, path) {
                    Ok(bundled) => {
                        if let Some(user_dir) = &self.user_dir {
                            let personal = PersonalGlossary::open(
                                lang,
                                user_dir.join(format!("user-glossary-{}.tsv", lang.code())),
                            );
                            Box::new(LayeredTranslator::new(bundled, personal))
                        } else {
                            Box::new(bundled)
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, path = %path.display(), "learning language glossary failed to load");
                        return;
                    }
                }
            }
        };
        self.engine.flush_learning();
        self.engine.set_translator(translator);
        self.glossary_sig = next_sig;
    }

    pub(in crate::session::input) fn find_glossary(&self, language: Language) -> Option<PathBuf> {
        let stem = format!("glossary-{}", language.code());
        if let Some(user_dir) = &self.user_dir {
            let downloaded = downloaded_glossary(&user_dir.join("downloads"), language);
            if downloaded.is_file() {
                return Some(downloaded);
            }
            let legacy = packed_or_tsv(&user_dir.join("glossaries"), &stem);
            if legacy.is_file() {
                return Some(legacy);
            }
        }
        let data_dir = self.data_dir.as_ref()?;
        let bundled = packed_or_tsv(data_dir, &stem);
        bundled.is_file().then_some(bundled)
    }

    /// 同步通讯录联系人到词库引擎（空数组即清空），返回接入的联系人名字数。
    pub fn set_contacts(&mut self, contacts: &[qingjian_core::Contact], details: bool) -> usize {
        self.contact_details = details;
        self.engine.set_contacts(contacts)
    }

    /// 重新加载用户常用语输入码表到输入引擎。
    pub fn reload_phrases(&mut self) {
        let Some(dir) = self.user_dir.as_deref() else {
            return;
        };
        if let Err(error) = self
            .engine
            .set_custom_phrases(PhraseBook::open(dir).custom_phrases())
        {
            tracing::warn!(%error, "failed to reload phrases");
        }
    }

    /// 立即刷新学习数据到磁盘。
    pub fn flush_learning(&mut self) {
        self.engine.flush_learning();
    }
}
