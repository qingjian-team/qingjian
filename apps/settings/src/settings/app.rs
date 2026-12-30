//! 接上 bamboo-slip：建界面、处理消息、后台任务完成时叫醒。

use std::sync::Arc;
use std::time::Instant;

use bamboo_slip::taffy::NodeId;
use bamboo_slip::{
    App, FamilyList, FamilyTable, Key, Look, ParentWindow, RenderError, TextPainter, Ui, Waker,
};

use qingjian_download::Item;
use qingjian_download::is_safe_link;

use super::gloss::GlossColumn;
use super::{SIZES, Settings};

use crate::i18n::tr;
use crate::jobs::download::{describe, notify};
use crate::library::{self, Library};
use crate::message::{Message, Popup, TextKind};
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
                | Message::RequestRemove(..)
                | Message::ConfirmRemove
                | Message::RemoveGlossary(_)
                | Message::VocabularyExport(_)
                | Message::ImportPhrases
                | Message::ExportPhrases
                | Message::ImportBlocked
                | Message::ExportBlocked
                | Message::ImportChineseGloss
                | Message::ExportChineseGloss
        ) {
            self.notice = None;
        }
        // 「撤销」只跟着刚换主题的那句话，做了别的就作废；主题自己的消息由 theme_message 收
        if !matches!(message, Message::Theme(_)) {
            self.gallery.undo = None;
        }
        // 几选一的下拉菜单与输入框右键菜单点了一项发的是那一项自己的消息，这里统一收起
        if matches!(
            self.menu,
            Some(Popup::Choice(_) | Popup::TextField { .. } | Popup::SearchField { .. })
        ) && !matches!(message, Message::OpenMenu(_))
        {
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
                let target = self.back.pop().or_else(|| self.page.parent());
                if let Some(page) = target {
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
            Message::DeletePhrase => self.save_phrase(true),
            Message::ClosePhrase => self.close_phrase(),
            Message::SetPhrasePosition(pos) => {
                self.menu = None;
                self.set_phrase_position(pos);
            }
            Message::StepPhraseWeight(delta) => self.step_phrase_weight(delta),
            Message::PhrasesTable(event) => self.handle_phrase_table(event),
            Message::DeletePhrasesDirect(indices) => {
                self.menu = None;
                self.delete_phrases(&indices);
            }
            Message::ConfirmDeletePhrases => self.confirm_delete_phrases(),
            Message::CancelDeletePhrases => self.phrase_delete_confirm = None,
            Message::ImportPhrases => {
                self.menu = None;
                self.import_phrases();
                // 结果写在状态行，选着行时那里是批量操作
                self.phrase_table.clear();
            }
            Message::ExportPhrases => {
                self.menu = None;
                self.export_phrases();
                // 结果写在状态行，选着行时那里是批量操作
                self.phrase_table.clear();
            }
            Message::LearnedTable(event) => self.handle_learned_table(event),
            Message::LearnedFilter(kind) => {
                self.menu = None;
                self.learned_filter = kind;
                self.learned_table.clear();
            }
            Message::DeleteLearnedDirect(indices) => {
                self.menu = None;
                self.delete_learned(&indices);
            }
            Message::ConfirmDeleteLearned => self.confirm_delete_learned(),
            Message::CancelDeleteLearned => self.learned_delete_confirm = None,
            Message::ImportLearned => {
                self.menu = None;
                self.import_learned();
                // 结果写在状态行，选着行时那里是批量操作
                self.learned_table.clear();
            }
            Message::ExportLearned => {
                self.menu = None;
                self.export_learned();
                // 结果写在状态行，选着行时那里是批量操作
                self.learned_table.clear();
            }
            Message::RequestClearLearned => {
                self.menu = None;
                if !self.learned_entries.is_empty() {
                    self.learned_clear_confirm = true;
                }
            }
            Message::ConfirmClearLearned => self.confirm_clear_learned(),
            Message::CancelClearLearned => self.learned_clear_confirm = false,
            Message::BlockedTable(event) => self.handle_blocked_table(event),
            Message::AddBlockedInline => self.start_blocked_edit(None),
            Message::EditBlockedInline(index) => self.start_blocked_edit(Some(index)),
            Message::CommitBlockedInline => self.commit_blocked_inline(),
            Message::CancelBlockedInline => self.cancel_blocked_inline(),
            Message::DeleteBlockedDirect(indices) => {
                self.menu = None;
                self.delete_blocked(&indices);
            }
            Message::SetBlockedExact(index, exact) => {
                self.menu = None;
                self.set_blocked_exact(index, exact);
            }
            Message::ConfirmDeleteBlocked => self.confirm_delete_blocked(),
            Message::CancelDeleteBlocked => self.blocked_delete_confirm = None,
            Message::ImportBlocked => {
                self.menu = None;
                self.import_blocked();
                // 结果写在状态行，选着行时那里是批量操作
                self.blocked_table.clear();
            }
            Message::ExportBlocked => {
                self.menu = None;
                self.export_blocked();
                // 结果写在状态行，选着行时那里是批量操作
                self.blocked_table.clear();
            }
            Message::GlossTable(event) => self.handle_gloss_table(event),
            Message::AddGlossInline => self.start_gloss_edit(None, GlossColumn::Word),
            Message::EditGlossInline(index) => {
                self.start_gloss_edit(Some(index), GlossColumn::Word)
            }
            Message::CommitGlossInline => self.commit_gloss_inline(),
            Message::LeaveGlossInline => self.leave_gloss_inline(),
            Message::CancelGlossInline => self.cancel_gloss_inline(),
            Message::DeleteGlossDirect(indices) => {
                self.menu = None;
                self.delete_glosses(&indices);
            }
            Message::ConfirmDeleteGloss => self.confirm_delete_glosses(),
            Message::CancelDeleteGloss => self.gloss_delete_confirm = None,
            Message::ImportChineseGloss => {
                self.menu = None;
                self.import_chinese_gloss();
                // 结果写在状态行，选着行时那里是批量操作
                self.gloss_table.clear();
            }
            Message::ExportChineseGloss => {
                self.menu = None;
                self.export_chinese_gloss();
                // 结果写在状态行，选着行时那里是批量操作
                self.gloss_table.clear();
            }
            Message::Undo => match self.page {
                crate::page_id::PageId::Phrases => self.undo_phrases(),
                crate::page_id::PageId::Learned => self.undo_learned(),
                crate::page_id::PageId::Blocked => self.undo_blocked(),
                crate::page_id::PageId::ChineseGloss => self.undo_glosses(),
                _ => {}
            },
            Message::ImportTheme => self.import_theme(),
            Message::Theme(message) => self.theme_message(message),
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
            Message::RequestRemove(kind, stem) => self.request_remove(kind, stem),
            Message::ConfirmRemove => self.confirm_remove(),
            Message::CancelRemove => self.remove_confirm = None,
            Message::RemoveGlossary(stem) => self.remove_glossary(&stem),
            Message::ExportDict(stem) => {
                self.menu = None;
                self.export_dict(&stem);
            }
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
                let before = self.fields.get(&id).map(|field| field.text().to_owned());
                if let Some(copied) = self
                    .fields
                    .get_mut(&id)
                    .and_then(|field| field.apply(&edit))
                {
                    bamboo_slip::set_clipboard(&copied);
                }
                // 只挪光标不算改搜索词，选着的行还留着
                if self.fields.get(&id).map(|field| field.text()) != before.as_deref() {
                    self.search_text_changed(id);
                }
            }
            Message::PasteField(id) => {
                if let Some(text) = bamboo_slip::clipboard_text() {
                    let before = self.fields.get(&id).map(|field| field.text().to_owned());
                    if let Some(field) = self.fields.get_mut(&id) {
                        field.apply(&bamboo_slip::Edit::Text(bamboo_slip::TextInput::Insert(
                            text,
                        )));
                    }
                    if self.fields.get(&id).map(|field| field.text()) != before.as_deref() {
                        self.search_text_changed(id);
                    }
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
            Message::DownloadUpdate => {
                if let Some(package) = self
                    .update
                    .available(&self.config.update)
                    .and_then(|found| found.package)
                {
                    self.update_package.start(package, self.waker.clone());
                }
            }
            Message::CancelUpdate => self.update_package.cancel(),
            Message::InstallUpdate => {
                if let Some(found) = self.update.available(&self.config.update)
                    && let Some(package) = found.package
                {
                    self.update_package
                        .install(&found.version, package, self.waker.clone());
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
                if section == "general" && key == "learning_language" {
                    self.sync_translation_branch();
                }
            }
            Message::SetList(section, key, values) => self.write_list(section, key, &values),
            Message::SetCodeRule(key, value) => {
                if let Some(id) = self.config.general.code() {
                    self.write(&format!("code.{id}"), key, value);
                }
            }
            Message::SetThemeFont(slot, font) => {
                self.menu = None;
                self.set_theme_font(slot, font);
            }
            Message::OpenMenu(popup) => {
                if matches!(popup, Popup::Font(_)) && self.fonts.is_none() {
                    self.fonts = Some(fonts::families());
                }
                self.menu = Some(popup);
            }
            Message::CloseMenu => self.menu = None,
            Message::Size(kind, delta) => {
                let value = (self.size(kind) + delta as f32).clamp(*SIZES.start(), *SIZES.end());
                let key = match kind {
                    TextKind::Candidate => "candidate_font_size",
                    TextKind::Preedit => "preedit_font_size",
                    TextKind::Annotation => "annotation_font_size",
                    TextKind::Index => "index_font_size",
                };
                self.write("general", key, f64::from(value));
            }
            Message::Weight(kind, delta) => {
                let value = (i32::from(self.weight(kind)) + delta * 50).clamp(100, 900);
                let key = match kind {
                    TextKind::Candidate => "candidate_font_weight",
                    TextKind::Preedit => "preedit_font_weight",
                    TextKind::Annotation => "annotation_font_weight",
                    TextKind::Index => "index_font_weight",
                };
                self.write("general", key, i64::from(value));
            }
            Message::ResetSizes(kind) => {
                let (size, weight) = match kind {
                    TextKind::Candidate => ("candidate_font_size", "candidate_font_weight"),
                    TextKind::Preedit => ("preedit_font_size", "preedit_font_weight"),
                    TextKind::Annotation => ("annotation_font_size", "annotation_font_weight"),
                    TextKind::Index => ("index_font_size", "index_font_weight"),
                };
                self.write("general", size, 0.0);
                self.write("general", weight, 0_i64);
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
            Message::Search(edit) => self.search_edit(&edit),
            Message::PasteSearch => {
                if let Some(text) = bamboo_slip::clipboard_text() {
                    self.search_edit(&bamboo_slip::Edit::Text(bamboo_slip::TextInput::Insert(
                        text,
                    )));
                }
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
        self.serif = table.intern(FamilyList(vec![
            "Songti SC".to_owned(),
            "SimSun".to_owned(),
            "Noto Serif CJK SC".to_owned(),
        ]));
        text.use_families(&Arc::new(table));
    }

    /// 窗口起来、拿到叫醒的句柄时取一次词库、模型与主题清单：进「词库」「实验功能」页时多半已经取好了。
    /// 有上次缓存的清单就先按它补下升级前开着的词库。
    fn set_waker(&mut self, waker: Waker) {
        self.dict_index.start(notify(Some(waker.clone())));
        self.model_index.start(notify(Some(waker.clone())));
        self.gallery.index.start(notify(Some(waker.clone())));
        self.gallery.images.borrow_mut().set_waker(waker.clone());
        self.waker = Some(waker);
        if let Some(path) = self.learning_path.clone() {
            self.habits_job.start(path);
        }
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
                self.sync_translation_branch();
                self.restore.done(&id);
                self.restore_next();
            }
            Some(Item::Theme(id)) => self.theme_downloaded(&id),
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
        if self.gallery.index.take_finished() {
            changed = true;
            self.theme_index_fetched();
        }
        // 取图线程每取到一张叫醒一次
        changed |= self.page == crate::page_id::PageId::MoreThemes || self.gallery.detail.is_some();
        changed |= self.model_index.take_finished();
        changed |= self.update_package.poll();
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

impl Settings {
    /// 侧栏搜索框的一次编辑：复制、剪切把选中的文字放上剪贴板，再按新的查询重筛。
    fn search_edit(&mut self, edit: &bamboo_slip::Edit) {
        if let Some(copied) = self.search.edit.apply(edit) {
            bamboo_slip::set_clipboard(&copied);
        }
        if !self.search.active() {
            self.search.index = None;
        } else if self.search.index.is_none() {
            self.search.index = Some(view::index(self));
        }
        self.search.refresh();
    }
}
