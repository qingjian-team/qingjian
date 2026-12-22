//! 词库导入完成后的收尾，升级后补下词库。

use bamboo_slip::Key;
use qingjian_core::Language;
use qingjian_download::Item;
use qingjian_platform::code_schemes::WUBI86;
use qingjian_platform::code_tables::STROKE;

use super::Settings;

#[cfg(not(windows))]
use crate::i18n::tr;
use crate::i18n::tr_args;
use crate::jobs::download::notify;
use crate::jobs::import::{CodeTarget, Report};
use crate::library::{self, Kind, Library};

/// 待二次确认移除的自己导入的词库或码表。
#[derive(Debug, Clone)]
pub struct RemoveConfirm {
    pub kind: Kind,

    pub stem: String,

    pub name: String,
}

impl Settings {
    /// 导入的形码词库记给哪套方案：现在选的形码方案，没开形码就是 86 五笔。
    pub(super) fn code_target(&self) -> CodeTarget {
        let id = self
            .config
            .general
            .code()
            .unwrap_or_else(|| WUBI86.to_owned());
        CodeTarget {
            label: self.library.code_scheme_label(&id),
            id,
        }
    }

    /// 导入完了：之前关掉过的同名词库重新打开（码表改成用刚导入的那张），重扫清单，把结果显示出来。
    pub(super) fn imported(&mut self, report: Report) {
        let kind = report.kind;
        let (section, key) = kind.disabled_key();
        let disabled = match kind {
            Kind::Dictionary | Kind::CodeWords => &self.config.dictionaries.disabled,
            Kind::CodeTable => &self.config.aux_code.disabled,
        };
        let kept: Vec<String> = disabled
            .iter()
            .filter(|stem| !report.imported.contains(stem))
            .cloned()
            .collect();
        if kept.len() != disabled.len() {
            self.write_list(section, key, &kept);
        }
        if kind == Kind::CodeTable
            && let Some(stem) = report.imported.last()
        {
            self.write("aux_code", "scheme", stem.as_str());
        }
        self.library = Library::scan();
        self.notice = Some((kind.slot(), report.lines.join("\n")));
    }

    /// 把「我的词库」里的一本导出成 TSV：选存到哪，后台写出，结果显示在词库那一组下面。
    pub(super) fn export_dict(&mut self, stem: &str) {
        let started = self
            .export
            .start(stem.to_owned(), self.window.clone(), self.waker.clone());
        #[cfg(not(windows))]
        if started {
            self.notice = Some((Kind::Dictionary.slot(), tr("library.exporting").to_owned()));
        }
        #[cfg(windows)]
        let _ = started;
    }

    /// 请求移除一本词库或码表：设置里下载的词库随时能再下，直接移除；自己导入的词库或码表先弹确认框。
    pub(super) fn request_remove(&mut self, kind: Kind, stem: String) {
        self.menu = None;
        if library::downloaded(kind, &stem) {
            self.remove_entry(kind, &stem);
            return;
        }
        let name = self
            .library
            .imported(kind)
            .iter()
            .find(|entry| entry.stem == stem)
            .map_or_else(|| stem.clone(), |entry| entry.name.clone());
        self.remove_confirm = Some(RemoveConfirm { kind, stem, name });
    }

    /// 确认弹窗里点「移除」后真正执行移除。
    pub(super) fn confirm_remove(&mut self) {
        if let Some(confirm) = self.remove_confirm.take() {
            self.remove_entry(confirm.kind, &confirm.stem);
        }
    }

    /// 执行移除词库或码表：若移除的是当前正在用的辅码码表，自动回退到笔画码。
    fn remove_entry(&mut self, kind: Kind, stem: &str) {
        let name = self
            .library
            .imported(kind)
            .iter()
            .find(|entry| entry.stem == stem)
            .map_or_else(|| stem.to_owned(), |entry| entry.name.clone());
        let active_code = kind == Kind::CodeTable
            && self.config.aux_code.pick(
                self.library
                    .aux_options()
                    .iter()
                    .map(|entry| entry.stem.as_str()),
            ) == Some(stem);
        match library::remove(kind, stem) {
            Ok(()) => {
                if active_code {
                    self.write("aux_code", "scheme", STROKE);
                    self.notice = Some((
                        kind.slot(),
                        tr_args("codes.removed_used", &[("name", &name)]),
                    ));
                } else {
                    self.notice =
                        Some((kind.slot(), tr_args("common.removed", &[("name", &name)])));
                }
            }
            Err(error) => {
                self.notice = Some((kind.slot(), error));
            }
        }
        self.library = Library::scan();
    }

    /// 直接移除一张下载的外语释义表（可随时重新下载，不弹窗）。
    pub(super) fn remove_glossary(&mut self, stem: &str) {
        self.menu = None;
        let name = self
            .library
            .glossaries
            .iter()
            .find(|entry| entry.stem == stem)
            .map_or_else(|| stem.to_owned(), |entry| entry.name.clone());
        match library::remove_glossary(stem) {
            Ok(()) => {
                self.notice = Some((
                    "dicts_download",
                    tr_args("common.removed", &[("name", &name)]),
                ));
            }
            Err(error) => {
                self.notice = Some(("dicts_download", error));
            }
        }
        self.library = Library::scan();
        self.sync_translation_branch();
    }

    /// 译文语言没装释义表时自动展开 Windows 的「译文」卡片，让下载入口立即可见；装好或切走后收起。
    pub(super) fn sync_translation_branch(&mut self) {
        let key = Key::ROOT.child(("branch", "translation"));
        let missing = !self.config.general.learning_language_off()
            && self
                .config
                .general
                .learning_language
                .parse::<Language>()
                .is_ok_and(|lang| !self.library.glossary_languages.contains(&lang));
        if missing {
            if !self.expanded.contains(&key) {
                self.expanded.push(key);
            }
        } else {
            self.expanded.retain(|item| *item != key);
        }
    }

    /// 升级后要补下的词库全部排进下载队列（已经在下、在排的不重复加）。词库清单到手时调；
    /// 失败的这次不重试，下次打开设置再排。
    pub(super) fn restore_next(&mut self) {
        let index = self.dict_index.state().items;
        for entry in self.restore.pending(&self.config, &self.library, &index) {
            if self
                .download
                .stage_of(&Item::Dict(entry.id.clone()))
                .is_some()
            {
                continue;
            }
            tracing::info!(id = entry.id, "restoring dictionary after upgrade");
            if let Err(error) = self
                .download
                .start(entry.target(), notify(self.waker.clone()))
            {
                tracing::warn!(id = entry.id, %error, "restore download not started");
            }
        }
    }
}
