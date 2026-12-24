//! 「获取更多主题」的状态与动作：主题清单、下载完装上并换过去、更新、移除。

use std::cell::RefCell;
use std::cmp::Reverse;
use std::path::PathBuf;

use qingjian_download::Item;
use qingjian_download::themes::{ThemeEntry, ThemeIndex};
use qingjian_platform::CandidateRenderer;
use qingjian_render::{Theme, ThemeLibrary};
use qingjian_update::Version;

use super::{SLOT, check_min_qingjian, import_theme_archive};
use crate::i18n::tr_args;
use crate::jobs::download::{describe, downloads_dir, notify};
use crate::jobs::theme_images::ThemeImages;
use crate::jobs::update_check::VERSION;
use crate::message::{FieldId, Surface, ThemeMessage};
use crate::page_id::PageId;
use crate::settings::Settings;
use crate::system::paths;

/// 移除了正在用的主题后换成它。
const DEFAULT_THEME: &str = "qingjian";

pub struct ThemeGallery {
    pub index: ThemeIndex,

    pub images: RefCell<ThemeImages>,

    /// 筛选的风格标签（主题里写的原文），`None` 是全部。
    pub tag: Option<String>,

    pub detail: Option<ThemeDetail>,

    /// 待确认移除的自己导入的主题：id 与名字。
    pub removing: Option<(String, String)>,

    /// 换主题前用的那个，提示还在时能换回去。
    pub undo: Option<String>,

    /// 最后点「下载」的：连着点了几个时只换成它，候选窗不跟着下载来回变。
    wanted: Option<String>,

    /// 进这一页时有更新的，排在最前；更新完不挪位置，卡片不会在指针底下跳走。
    first: Vec<String>,
}

/// 开着的详情窗。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeDetail {
    pub id: String,

    pub surface: Surface,

    pub dark: bool,
}

impl ThemeGallery {
    /// `cache` 是清单与图片缓存在哪。
    pub fn new(cache: Option<PathBuf>) -> Self {
        Self {
            index: ThemeIndex::new(cache.clone()),
            images: RefCell::new(ThemeImages::new(cache)),
            tag: None,
            detail: None,
            removing: None,
            undo: None,
            wanted: None,
            first: Vec::new(),
        }
    }
}

impl Settings {
    pub(in crate::settings) fn theme_message(&mut self, message: ThemeMessage) {
        self.menu = None;
        let undo = self.gallery.undo.take();
        match message {
            ThemeMessage::Fetch => {
                self.gallery.images.borrow_mut().clear();
                self.gallery.index.start(notify(self.waker.clone()));
            }
            ThemeMessage::Download(id) => self.download_theme(id),
            ThemeMessage::Use(id) => self.use_theme(&id),
            ThemeMessage::Undo => {
                if let Some(id) = undo {
                    self.migrate_legacy_font();
                    self.write("general", "theme", id);
                }
            }
            ThemeMessage::Tag(tag) => self.gallery.tag = tag,
            ThemeMessage::Open(id) => self.open_theme_detail(id),
            ThemeMessage::CloseDetail => {
                self.gallery.detail = None;
                // 从外观页打开的，看完就放掉图片；列表页离开时才放
                if self.page != PageId::MoreThemes {
                    self.gallery.images.borrow_mut().clear();
                }
            }
            ThemeMessage::Surface(surface) => {
                if let Some(detail) = &mut self.gallery.detail {
                    detail.surface = surface;
                }
            }
            ThemeMessage::Dark(dark) => {
                if let Some(detail) = &mut self.gallery.detail {
                    detail.dark = dark;
                }
            }
            ThemeMessage::RequestRemove(id) => self.request_remove_theme(id),
            ThemeMessage::ConfirmRemove => {
                if let Some((id, _)) = self.gallery.removing.take() {
                    self.remove_theme(&id);
                }
            }
            ThemeMessage::CancelRemove => self.gallery.removing = None,
            ThemeMessage::UseRenderer => {
                self.write("general", "renderer", CandidateRenderer::Qingjian.key());
            }
        }
    }

    /// 装着的用户主题；内置的不算。
    pub fn user_theme(&self, id: &str) -> Option<&Theme> {
        self.user_themes().iter().find(|theme| theme.id() == id)
    }

    /// 全部用户主题，按 id 排。
    pub fn user_themes(&self) -> &[Theme] {
        self.themes
            .themes()
            .get(Theme::builtins().len()..)
            .unwrap_or_default()
    }

    /// 清单里的这一个装着没有、有没有新版：没装是 `None`，装着且清单上版本更高是 `Some(true)`。
    pub fn theme_outdated(&self, entry: &ThemeEntry) -> Option<bool> {
        let local = self.user_theme(&entry.id)?;
        Some(newer(&entry.version, local.version()))
    }

    /// 几个装着的主题有新版。
    pub fn theme_updates(&self) -> usize {
        self.gallery
            .index
            .state()
            .items
            .iter()
            .filter(|entry| self.theme_outdated(entry) == Some(true))
            .count()
    }

    /// 清单里符合搜索与筛选的，进页时有更新的在前，其余照清单的先后。
    pub fn listed_themes(&self) -> Vec<ThemeEntry> {
        let query = self
            .fields
            .get(&FieldId::ThemeSearch)
            .map(|field| field.text().trim().to_lowercase())
            .unwrap_or_default();
        let mut items = self.gallery.index.state().items;
        items.retain(|entry| matches(entry, &query, self.gallery.tag.as_deref()));
        items.sort_by_key(|entry| Reverse(self.gallery.first.contains(&entry.id)));
        items
    }

    pub(in crate::settings) fn enter_theme_gallery(&mut self) {
        self.reload_themes();
        self.note_theme_updates();
    }

    /// 离开这一页：图片放掉，免得一直占着内存。
    pub(in crate::settings) fn leave_theme_gallery(&mut self) {
        self.gallery.images.borrow_mut().clear();
        self.gallery.undo = None;
        self.gallery.detail = None;
        self.gallery.removing = None;
    }

    /// 清单取完了：清掉旧版本的图片缓存，重新看哪些有更新。
    pub(in crate::settings) fn theme_index_fetched(&mut self) {
        let items = self.gallery.index.state().items;
        // 一个也没有多半是没取到，别把缓存清空了
        if !items.is_empty() {
            self.gallery.images.borrow().prune(&items);
        }
        self.note_theme_updates();
    }

    fn note_theme_updates(&mut self) {
        let items = self.gallery.index.state().items;
        self.gallery.first = items
            .iter()
            .filter(|entry| self.theme_outdated(entry) == Some(true))
            .map(|entry| entry.id.clone())
            .collect();
    }

    fn download_theme(&mut self, id: String) {
        let Some(entry) = self.gallery.index.entry(&id) else {
            return;
        };
        if needs_newer_app(&entry) {
            return;
        }
        if self.user_theme(&id).is_none() {
            self.gallery.wanted = Some(id);
        }
        if let Err(error) = self
            .download
            .start(entry.target(), notify(self.waker.clone()))
        {
            self.notice = Some((SLOT, describe(&error)));
        }
    }

    /// 主题包下好了：和手动导入走同一段校验与安装，再删掉包。新装的换过去，更新的不动正在用的。
    pub(in crate::settings) fn theme_downloaded(&mut self, id: &str) {
        let (Some(entry), Some(downloads), Some(themes_dir)) = (
            self.gallery.index.entry(id),
            downloads_dir(),
            paths::themes_dir(),
        ) else {
            return;
        };
        let update = self.user_theme(id).is_some();
        let package = downloads.join(entry.package());
        let result = import_theme_archive(&package, &themes_dir);
        let _ = std::fs::remove_file(&package);
        match result {
            Ok(imported) => {
                tracing::info!(
                    id = imported.id,
                    version = entry.version,
                    "theme downloaded"
                );
                self.reload_themes();
                self.previews.borrow_mut().clear_theme(&imported.id);
                if update {
                    self.notice = Some((
                        SLOT,
                        tr_args(
                            "more_themes.updated",
                            &[("name", &imported.name), ("version", &entry.version)],
                        ),
                    ));
                } else if self.gallery.wanted.as_deref() == Some(id) {
                    self.gallery.wanted = None;
                    self.use_theme(id);
                }
            }
            Err(error) => {
                tracing::warn!(id, reason = error.reason(), ?error, "theme install failed");
                self.notice = Some((
                    SLOT,
                    tr_args("appearance.theme_import_failed", &[("error", &error)]),
                ));
            }
        }
    }

    /// 换成这个主题，留一句能撤销的话。
    fn use_theme(&mut self, id: &str) {
        let Some(name) = self.user_theme(id).map(|theme| theme.name().to_owned()) else {
            return;
        };
        let old = self.config.general.theme_id().to_owned();
        if old == id {
            return;
        }
        self.migrate_legacy_font();
        self.write("general", "theme", id);
        self.gallery.undo = Some(old);
        self.notice = Some((SLOT, tr_args("more_themes.using", &[("name", &name)])));
    }

    /// 从正在用的排布与外观看起。
    fn open_theme_detail(&mut self, id: String) {
        let surface = match self.config.general.layout {
            qingjian_platform::LayoutMode::Vertical => Surface::Vertical,
            qingjian_platform::LayoutMode::Horizontal => Surface::Horizontal,
        };
        self.gallery.detail = Some(ThemeDetail {
            id,
            surface,
            dark: self.candidate_dark(),
        });
    }

    /// 清单里有的随时能再下，直接移除；清单里没有的是自己导入的，先确认。
    fn request_remove_theme(&mut self, id: String) {
        self.gallery.detail = None;
        let Some(theme) = self.user_theme(&id) else {
            return;
        };
        if self.gallery.index.entry(&id).is_some() {
            self.remove_theme(&id);
        } else {
            self.gallery.removing = Some((id, theme.name().to_owned()));
        }
    }

    fn remove_theme(&mut self, id: &str) {
        let (Some(name), Some(dir)) = (
            self.user_theme(id).map(|theme| theme.name().to_owned()),
            paths::themes_dir(),
        ) else {
            return;
        };
        self.download.cancel(&Item::Theme(id.to_owned()));
        // 先换走再删，输入法不会去读删了一半的目录
        if self.config.general.theme_id() == id {
            self.write("general", "theme", DEFAULT_THEME);
        }
        let text = match std::fs::remove_dir_all(dir.join(id)) {
            Ok(()) => tr_args("common.removed", &[("name", &name)]),
            Err(error) => {
                tracing::warn!(id, %error, "theme not removed");
                tr_args("more_themes.remove_failed", &[("error", &error)])
            }
        };
        self.reload_themes();
        self.previews.borrow_mut().clear_theme(id);
        self.notice = Some((SLOT, text));
    }

    pub(super) fn reload_themes(&mut self) {
        self.themes = ThemeLibrary::load(paths::themes_dir().as_deref());
    }
}

/// 主题要求的青简比正在运行的新。
pub fn needs_newer_app(entry: &ThemeEntry) -> bool {
    entry
        .min_qingjian
        .as_deref()
        .is_some_and(|required| check_min_qingjian(required, VERSION).is_err())
}

/// `listed` 的版本比 `local` 高；有一边不是版本号就不当有更新。
fn newer(listed: &str, local: &str) -> bool {
    matches!(
        (Version::parse(listed), Version::parse(local)),
        (Some(listed), Some(local)) if listed > local
    )
}

/// 名字、介绍、作者、标签（原文与界面语言的译名）里有搜索词；`query` 已是小写。
fn matches(entry: &ThemeEntry, query: &str, tag: Option<&str>) -> bool {
    let locale = bamboo_slip_i18n::locale();
    let tagged = tag.is_none_or(|tag| entry.tags.iter().any(|have| have.name == tag));
    let texts = [&entry.name, &entry.description, &entry.author.name];
    tagged
        && (texts
            .into_iter()
            .any(|text| text.to_lowercase().contains(query))
            || entry.tags.iter().any(|tag| {
                tag.name.contains(query) || tag.label(locale).to_lowercase().contains(query)
            }))
}

#[cfg(test)]
mod tests {
    use super::newer;

    #[test]
    fn only_a_higher_version_counts_as_an_update() {
        assert!(newer("0.2.0", "0.1.9"));
        assert!(!newer("0.1.0", "0.1.0"));
        assert!(!newer("0.1.0", "0.2.0"));
        assert!(!newer("0.2.0", ""));
    }
}
