//! 接上 bamboo-slip：建界面、处理消息、后台任务完成时叫醒。

use std::sync::Arc;
use std::time::Instant;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    App, FamilyList, FamilyTable, Key, Look, ParentWindow, RenderError, TextPainter, Ui, Waker,
};

use qingjian_download::Item;
use qingjian_download::dicts::is_safe_link;

use super::{SIZES, Settings};

use crate::i18n::tr;
use crate::jobs::download::{describe, notify};
use crate::library::{self, Library};
use crate::message::{FieldId, Message, Popup, SizeKind};
use crate::system::action::{self, Action};
use crate::system::fonts;
use crate::view;

impl App for Settings {
    type Message = Message;

    fn view(
        &self,
        ui: &mut Ui<Message>,
        scale: f32,
        size: (u32, u32),
    ) -> Result<NodeId, RenderError> {
        view::view(ui, self, scale, size)
    }

    fn update(&mut self, message: Message) -> bool {
        let armed = self.armed.take();
        let remove_armed = self.remove_armed.take();
        let dict_remove_armed = self.dict_remove_armed.take();
        let chinese_gloss_clear_armed = std::mem::take(&mut self.chinese_gloss_clear_armed);
        if !matches!(
            message,
            Message::Run(_)
                | Message::ImportTheme
                | Message::ImportConfig
                | Message::ExportConfig
                | Message::TestCloud
                | Message::CheckUpdate
                | Message::DownloadModel(_)
                | Message::DownloadDict(_)
                | Message::Import(_)
                | Message::ExportDict(_)
                | Message::VocabularyExport(_)
                | Message::ImportPhrases
                | Message::ExportPhrases
                | Message::ImportChineseGloss
                | Message::ExportChineseGloss
                | Message::ClearChineseGloss
        ) {
            self.notice = None;
        }
        // 几选一的下拉菜单点了一项发的是那一项自己的消息，这里统一收起
        if matches!(self.menu, Some(Popup::Choice(_))) && !matches!(message, Message::OpenMenu(_)) {
            self.menu = None;
        }
        match message {
            Message::Page(page) => {
                if page != self.page {
                    self.back.push(self.page);
                    self.forward.clear();
                }
                self.open_page(page);
            }
            Message::Back => {
                if let Some(page) = self.back.pop() {
                    self.forward.push(self.page);
                    self.open_page(page);
                }
            }
            Message::Forward => {
                if let Some(page) = self.forward.pop() {
                    self.back.push(self.page);
                    self.open_page(page);
                }
            }
            Message::SystemCtrlSpace(on) => self.set_ctrl_space(on),
            Message::Record(shortcut) => self.recording = Some(shortcut),
            Message::StopRecording => self.recording = None,
            Message::Recorded(shortcut, press) => match shortcut.accept(&press, &self.config) {
                Ok(value) if shortcut.taken(&value, &self.config) => {
                    self.notice = Some((shortcut.title(), tr("shortcut.hotkey_taken").to_owned()));
                }
                Ok(value) => {
                    let (section, key) = shortcut.config_key();
                    self.write(section, key, value);
                    self.recording = None;
                }
                Err(reason) => self.notice = Some((shortcut.title(), reason)),
            },
            Message::ResetShortcuts => self.reset_shortcuts(),
            Message::OpenPhrase(index) => self.open_phrase(index),
            Message::SavePhrase => self.save_phrase(false),
            Message::DeletePhrase => {
                let confirmed = self
                    .phrase
                    .as_ref()
                    .is_some_and(|editor| editor.confirm_delete);
                if confirmed {
                    self.save_phrase(true);
                } else if let Some(editor) = self.phrase.as_mut() {
                    editor.confirm_delete = true;
                }
            }
            Message::ClosePhrase => self.close_phrase(),
            Message::StepPhrasePosition(delta) => self.step_phrase_position(delta),
            Message::StepPhraseWeight(delta) => self.step_phrase_weight(delta),
            Message::TogglePhrase(index) => {
                let shown = self.config.custom_phrases.get(index).cloned();
                self.refresh_phrases();
                let mut list = self.config.custom_phrases.clone();
                // 重读后这个位置换了别的短语就不动，页面上已经是新列表，再点一次即可
                if let Some(phrase) = list.get_mut(index)
                    && Some(&*phrase) == shown.as_ref()
                {
                    phrase.enabled = !phrase.enabled;
                    self.write_phrases(&list).unwrap_or_else(|error| {
                        self.notice = Some(("phrases", error));
                    });
                }
            }
            Message::ImportPhrases => {
                self.menu = None;
                self.import_phrases();
            }
            Message::ExportPhrases => {
                self.menu = None;
                self.export_phrases();
            }
            Message::PhraseSearchMode(mode) => {
                if self.phrase_search_mode != mode {
                    self.phrase_search_mode = mode;
                    self.phrase_page = 0;
                }
            }
            Message::PhrasePage(page) => self.phrase_page = page,
            Message::ChineseGlossView(open) => self.set_chinese_gloss_view(open),
            Message::GlossPage(page) => self.chinese_gloss_page = page,
            Message::OpenGloss(word) => self.open_gloss(word),
            Message::SaveGloss => self.save_gloss(false),
            Message::DeleteGloss => {
                let confirmed = self
                    .gloss_editor
                    .as_ref()
                    .is_some_and(|editor| editor.confirm_delete);
                if confirmed {
                    self.save_gloss(true);
                } else if let Some(editor) = self.gloss_editor.as_mut() {
                    editor.confirm_delete = true;
                }
            }
            Message::CloseGloss => self.close_gloss(),
            Message::ImportChineseGloss => {
                self.menu = None;
                self.import_chinese_gloss();
            }
            Message::ExportChineseGloss => {
                self.menu = None;
                self.export_chinese_gloss();
            }
            Message::ClearChineseGloss => {
                if chinese_gloss_clear_armed {
                    self.clear_chinese_gloss();
                } else {
                    self.chinese_gloss_clear_armed = true;
                }
            }
            Message::ImportTheme => self.import_theme(),
            Message::ImportConfig => self.import_config(),
            Message::ExportConfig => self.export_config(),
            Message::Import(kind) => {
                match self.import.start(
                    kind,
                    self.code_target(),
                    self.window.as_ref(),
                    self.waker.clone(),
                ) {
                    Ok(true) => {
                        self.notice = Some((kind.slot(), tr("common.importing").to_owned()))
                    }
                    Ok(false) => {}
                    Err(error) => self.notice = Some((kind.slot(), error)),
                }
            }
            Message::Remove(kind, stem) => {
                self.menu = None;
                if let Err(error) = library::remove(kind, &stem) {
                    self.notice = Some((kind.slot(), error));
                }
                self.library = Library::scan();
            }
            Message::ExportDict(stem) => {
                self.menu = None;
                self.export_dict(&stem);
            }
            Message::BlockWord(word, add) => self.change_blocked_word(&word, add),
            Message::ModeKey(key, letter) => {
                let mode = self.config.shortcut.mode.sanitized();
                let (current, other, other_key) = if key == "expression" {
                    (mode.expression, mode.question, "question")
                } else {
                    (mode.question, mode.expression, "expression")
                };
                if letter != qingjian_core::ModeKeys::DISABLED && letter == other {
                    self.write(
                        "shortcut",
                        other_key,
                        qingjian_core::ModeKeys::key_string(current),
                    );
                }
                self.write("shortcut", key, qingjian_core::ModeKeys::key_string(letter));
            }
            Message::VocabularyView(_)
            | Message::VocabularyLanguage(_)
            | Message::VocabularyDay(_)
            | Message::VocabularyFilter(_)
            | Message::VocabularySort(_)
            | Message::VocabularyPage(_)
            | Message::VocabularyKnown(..)
            | Message::VocabularyRemove(_)
            | Message::VocabularyClear
            | Message::VocabularyExport(_) => self.vocabulary_message(message),
            Message::Edit(id, edit) => {
                if id == FieldId::VocabularySearch
                    && let Some(vocabulary) = self.vocabulary.as_mut()
                {
                    vocabulary.page = 0;
                }
                if id == FieldId::PhraseSearch {
                    self.phrase_page = 0;
                }
                if id == FieldId::GlossSearch {
                    self.chinese_gloss_page = 0;
                }
                if let Some(copied) = self
                    .fields
                    .get_mut(&id)
                    .and_then(|field| field.apply(&edit))
                {
                    bamboo_slip::set_clipboard(&copied);
                }
            }
            Message::CheckUpdate => {
                if !self.update.running() {
                    let started = self.update.start(&self.config.update, self.waker.clone());
                    self.notice = Some((
                        "update",
                        started
                            .err()
                            .unwrap_or_else(|| tr("about.checking").to_owned()),
                    ));
                }
            }
            Message::DownloadModel(id) => {
                let entry = self.model_index.entry(&id);
                let target = entry.as_ref().and_then(|entry| entry.target());
                let started = match target {
                    Some(target) => {
                        // Windows 上知意 CPU 快路径会持续 mmap 权重文件；原地更新正开着的模型时先临时关掉，
                        // 让后台输入法释放句柄后再换目录，更新完成或取消/失败时再恢复开启。
                        let pause_active = cfg!(windows)
                            && entry
                                .as_ref()
                                .is_some_and(|e| e.installed() && self.model_on(e));
                        let result = self
                            .download
                            .start(target, notify(self.waker.clone()))
                            .map_err(|error| describe(&error));
                        if result.is_ok() && pause_active {
                            self.use_model(None);
                            self.paused_for_update = Some(id);
                        }
                        result
                    }
                    None => Err(tr("download.not_needed").to_owned()),
                };
                if let Err(error) = started {
                    self.notice = Some(("download", error));
                }
            }
            Message::FetchModelIndex => self.model_index.start(notify(self.waker.clone())),
            Message::FetchDictIndex => self.dict_index.start(notify(self.waker.clone())),
            Message::DownloadDict(id) => {
                if let Some(entry) = self.dict_index.entry(&id)
                    && let Err(error) = self
                        .download
                        .start(entry.target(), notify(self.waker.clone()))
                {
                    self.notice = Some(("dicts_download", describe(&error)));
                }
            }
            Message::DictShelf(shelf) => self.dict_shelf = shelf,
            Message::RemoveDownload(id) => {
                if dict_remove_armed.as_ref() != Some(&id) {
                    self.dict_remove_armed = Some(id);
                } else if let Some(entry) = self.dict_index.entry(&id) {
                    let stem = entry.stem();
                    let removed = if entry.glossary_language().is_some() {
                        library::remove_glossary(&stem)
                    } else {
                        library::remove(library::Kind::Dictionary, &stem)
                    };
                    if let Err(error) = removed {
                        self.notice = Some(("dicts_download", error));
                    }
                    self.library = Library::scan();
                }
            }
            Message::OpenLink(url) => {
                if is_safe_link(&url)
                    && let Err(error) = action::open(&url)
                {
                    self.notice = Some(("dicts_download", error));
                }
            }
            Message::CancelDownload(item) => {
                self.download.cancel(&item);
                if let Item::Model(id) = &item
                    && self.paused_for_update.as_deref() == Some(id.as_str())
                {
                    let paused = self.paused_for_update.take();
                    if let Some(entry) = paused.and_then(|id| self.model_index.entry(&id))
                        && entry.installed()
                    {
                        self.use_model(Some(&entry));
                    }
                }
            }
            Message::UseModel(id) => {
                let entry = id.and_then(|id| self.model_index.entry(&id));
                self.use_model(entry.as_ref());
            }
            Message::RemoveModel(id) => {
                if remove_armed.as_ref() != Some(&id) {
                    self.remove_armed = Some(id);
                } else if let Some(entry) = self.model_index.entry(&id) {
                    // 先关掉再删，输入法不会去读删了一半的目录
                    if self.model_on(&entry) {
                        self.use_model(None);
                    }
                    if let Err(error) = entry.remove() {
                        self.notice = Some(("download", error));
                    }
                }
            }
            Message::Commit(id) => self.commit(id),
            Message::Cancel(id) => self.reset_field(id),
            Message::TestCloud => {
                if !self.cloud_test.running() {
                    let text = match self
                        .cloud_test
                        .start(&self.config.predict, self.waker.clone())
                    {
                        Ok(()) => tr("cloud.testing").to_owned(),
                        Err(error) => error,
                    };
                    self.notice = Some(("cloud", text));
                }
            }
            Message::Set(section, key, value) => {
                self.menu = None;
                if section == "general" && key == "theme" {
                    self.migrate_legacy_font();
                }
                self.write(section, key, value);
            }
            Message::SetList(section, key, values) => self.write_list(section, key, &values),
            Message::SetCodeRule(key, value) => {
                if let Some(id) = self.config.general.code() {
                    self.write(&format!("code.{id}"), key, value);
                }
            }
            Message::SetThemeFont(font) => {
                self.menu = None;
                self.set_theme_font(font);
            }
            Message::OpenMenu(popup) => {
                if popup == Popup::Font && self.fonts.is_none() {
                    self.fonts = Some(fonts::families());
                }
                self.menu = Some(popup);
            }
            Message::CloseMenu => self.menu = None,
            Message::Size(kind, delta) => {
                let value = (self.size(kind) + delta as f32).clamp(*SIZES.start(), *SIZES.end());
                let key = match kind {
                    SizeKind::Candidate => "candidate_font_size",
                    SizeKind::Annotation => "annotation_font_size",
                };
                self.write("general", key, f64::from(value));
            }
            Message::Weight(delta) => {
                let value = (i32::from(self.weight()) + delta * 100).clamp(100, 900);
                self.write("general", "candidate_font_weight", i64::from(value));
            }
            Message::ResetSizes => {
                self.write("general", "candidate_font_size", 0.0);
                self.write("general", "annotation_font_size", 0.0);
                self.write("general", "candidate_font_weight", 0_i64);
            }
            Message::Run(action) => {
                // 清空要点两下：第一下只是把按钮换成确认
                if matches!(action, Action::ClearInputLog | Action::ClearClipboard)
                    && armed != Some(action)
                {
                    self.armed = Some(action);
                    self.notice = None;
                } else {
                    self.notice = action.run(&self.path).map(|text| (action.slot(), text));
                }
            }
            Message::ExcludeClipboardApp => self.exclude_clipboard_app(),
            Message::ToggleSources => self.sources_open = !self.sources_open,
            Message::Expand(key) => {
                if let Some(at) = self.expanded.iter().position(|open| *open == key) {
                    self.expanded.remove(at);
                } else {
                    self.expanded.push(key);
                }
            }
            Message::StatsCloud(cloud) => self.stats_cloud = cloud,
            Message::Search(edit) => {
                self.search.edit.apply(&edit);
                if !self.search.active() {
                    self.search.index = None;
                } else if self.search.index.is_none() {
                    self.search.index = Some(view::index(self));
                }
                self.search.refresh();
            }
            Message::SearchCommit => {
                if !self.search.hits.is_empty() {
                    return self.update(Message::Jump(self.search.hot.unwrap_or(0)));
                }
            }
            Message::SearchStep(down) => self.search.step(down),
            Message::ClearSearch => self.search.clear(),
            Message::OpenDoc(url) => {
                if let Err(error) = action::open(&url) {
                    tracing::warn!(%error, url, "打开文档失败");
                }
            }
            Message::Jump(index) => {
                if let Some(hit) = self.search.hits.get(index).cloned() {
                    // 收在展开卡片里的一项先把卡片打开，跳过去才看得见
                    if let Some(region) = hit.region
                        && !self.expanded.contains(&region)
                    {
                        self.expanded.push(region);
                    }
                    self.update(Message::Page(hit.page));
                    self.spotlight(hit.key);
                    // Windows 的结果是搜索框下的浮层，跳过去就收起；侧栏里的结果留着接着点
                    if view::look::current() == Look::Fluent {
                        self.search.clear();
                    }
                }
            }
            Message::Quit => return false,
        }
        true
    }

    /// 界面语言在侧栏里换了，汉字的地区字形跟着换（繁体中文界面用台湾字形）。
    fn locale(&self) -> Option<&str> {
        Some(qingjian_platform::glyph_locale::ui_glyph_locale())
    }

    fn setup(&mut self, text: &mut TextPainter) {
        let mut table = FamilyTable::new(FamilyList::system());
        self.serif = table.intern(&FamilyList(vec![
            "Songti SC".to_owned(),
            "SimSun".to_owned(),
            "Noto Serif CJK SC".to_owned(),
        ]));
        text.use_families(&Arc::new(table));
    }

    /// 窗口起来、拿到叫醒的句柄时取一次词库与模型清单：进「词库」「实验功能」页时多半已经取好了。
    /// 有上次缓存的清单就先按它补下升级前开着的词库。
    fn set_waker(&mut self, waker: Waker) {
        self.dict_index.start(notify(Some(waker.clone())));
        self.model_index.start(notify(Some(waker.clone())));
        self.waker = Some(waker);
        self.restore_next();
    }

    fn set_window(&mut self, window: ParentWindow) {
        self.window = Some(window);
    }

    fn wake(&mut self) -> bool {
        let mut changed = self.search.expire(Instant::now());
        if let Some(text) = self.cloud_test.finish() {
            self.notice = Some(("cloud", text));
            changed = true;
        }
        if let Some(report) = self.import.finish() {
            self.imported(report);
            changed = true;
        }
        if let Some(outcome) = self.export.finish() {
            if let Some(text) = outcome {
                self.notice = Some((library::Kind::Dictionary.slot(), text));
            }
            changed = true;
        }
        // 下载线程每报一次进度都叫醒一次，重画进度条
        changed |= self.download.stage().is_some();
        match self.download.finished() {
            // 下好了直接用上它：用户点下载就是想用
            Some(Item::Model(id)) => {
                if self.paused_for_update.as_deref() == Some(id.as_str()) {
                    self.paused_for_update = None;
                }
                let entry = self.model_index.entry(&id);
                self.use_model(entry.as_ref());
                self.restore_next();
            }
            // 下好的词库和导入的一样缺省开着，重扫清单显示出来
            Some(Item::Dict(id)) => {
                self.library = Library::scan();
                self.restore.done(&id);
                self.restore_next();
            }
            None => {
                if let Some(id) = self.paused_for_update.as_ref() {
                    let item = Item::Model(id.clone());
                    let still_running = matches!(
                        self.download.stage_of(&item),
                        Some(
                            qingjian_download::Stage::Downloading { .. }
                                | qingjian_download::Stage::Queued
                                | qingjian_download::Stage::Installing
                        )
                    );
                    if !still_running {
                        let paused = self.paused_for_update.take();
                        if let Some(entry) = paused.and_then(|id| self.model_index.entry(&id))
                            && entry.installed()
                        {
                            self.use_model(Some(&entry));
                        }
                    }
                }
            }
        }
        if self.dict_index.take_finished() {
            changed = true;
            self.restore_next();
        }
        changed |= self.model_index.take_finished();
        if let Some(text) = self.update.finish(&self.config.update) {
            self.notice = Some(("update", text));
            changed = true;
        }
        changed
    }

    fn set_system_dark(&mut self, dark: bool) {
        self.system_dark = dark;
    }

    /// 切回设置窗口时重扫输入方案：用户多半是刚在访达 / 资源管理器里往 `schemes/` 放了方案。
    fn set_active(&mut self, active: bool) {
        if active {
            self.library.rescan_schemes();
        }
    }

    fn spotlight(&self) -> Option<Key> {
        self.search.spotlight.map(|(key, _)| key)
    }
}
