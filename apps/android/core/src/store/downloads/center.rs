//! 进程里唯一的一份下载状态：清单与下载队列，词库页每次来问都从这里读。关掉 App 进程下载也就停了，下次从头下。

use std::path::{Path, PathBuf};

use qingjian_download::dicts::{DictEntry, DictIndex};
use qingjian_download::{Downloads, Install, Item, Stage, Status};
use qingjian_format::{Container, Kind};

use super::{DownloadItem, DownloadPage, DownloadRequest, DownloadState, error_code};

pub(super) struct DownloadCenter {
    /// 下载目录：下面的 `dicts/`、`glossaries/`，清单缓存也放这里。
    dir: PathBuf,

    downloads: Downloads,

    index: DictIndex,
}

impl DownloadCenter {
    pub(super) fn new(dir: PathBuf) -> Self {
        Self {
            downloads: Downloads::new(Some(dir.clone())),
            index: DictIndex::new(Some(dir.clone())),
            dir,
        }
    }

    pub(super) fn dir(&self) -> &Path {
        &self.dir
    }

    pub(super) fn handle(&mut self, request: &DownloadRequest) -> DownloadPage {
        if request.fetch {
            self.index.start(None);
        }
        if let Some(id) = &request.download
            && let Some(entry) = self.index.entry(id)
            && !entry.needs_newer_app()
            && let Err(error) = self.downloads.start(entry.target(), None)
        {
            tracing::warn!(id, %error, "download not started");
        }
        if let Some(id) = &request.cancel {
            self.downloads.cancel(&Item::Dict(id.clone()));
        }
        if let Some(id) = &request.remove
            && let Some(entry) = self.index.entry(id)
        {
            let path = self.installed_path(&entry);
            if let Err(error) = std::fs::remove_file(&path) {
                tracing::warn!(id, %error, "downloaded file not removed");
            }
        }
        let mut installed = Vec::new();
        // 收完一个接着下队里的下一个，可能一下收好几个（排在后面的秒失败时）
        while let Some(item) = self.downloads.finished() {
            let Item::Dict(id) = item else { continue };
            installed.push(id);
        }
        self.page(installed)
    }

    fn page(&self, installed: Vec<String>) -> DownloadPage {
        let index = self.index.state();
        let (status, error) = match &index.status {
            Status::Idle => ("idle", String::new()),
            Status::Loading => ("loading", String::new()),
            Status::Fetched => ("fetched", String::new()),
            Status::Failed(error) => ("failed", error_code(error).to_owned()),
        };
        let items: Vec<DownloadItem> = index.items.iter().map(|entry| self.item(entry)).collect();
        let busy = items.iter().any(|item| {
            matches!(
                item.state,
                DownloadState::Queued | DownloadState::Downloading | DownloadState::Installing
            )
        }) || status == "loading";
        DownloadPage {
            status,
            error,
            items,
            contribute_url: index.contribute_url,
            installed,
            busy,
        }
    }

    fn item(&self, entry: &DictEntry) -> DownloadItem {
        let (mut done, mut total, mut error) = (0, 0, String::new());
        let state = match self.downloads.stage_of(&Item::Dict(entry.id.clone())) {
            Some(Stage::Queued) => DownloadState::Queued,
            Some(Stage::Downloading { done: d, total: t }) => {
                (done, total) = (d, t);
                DownloadState::Downloading
            }
            Some(Stage::Installing) => DownloadState::Installing,
            Some(Stage::Failed(reason)) => {
                error = error_code(&reason).to_owned();
                DownloadState::Failed
            }
            Some(Stage::Done) | None => self.installed_state(entry),
        };
        DownloadItem {
            id: entry.id.clone(),
            name: entry.name.clone(),
            glossary: entry.glossary_language().is_some(),
            language: entry.language.clone().unwrap_or_default(),
            description: entry.description.clone(),
            author: entry.author.name.clone(),
            license: entry.license.clone(),
            bytes: entry.bytes,
            state,
            done,
            total,
            error,
        }
    }

    /// 没在下时：装没装、装的是不是清单里这一版（版本号不同就算有更新，同桌面）。
    fn installed_state(&self, entry: &DictEntry) -> DownloadState {
        let kind = if entry.glossary_language().is_some() {
            Kind::Glossary
        } else {
            Kind::Dictionary
        };
        let installed = Container::open(&self.installed_path(entry), kind)
            .ok()
            .map(|container| container.metadata().version.clone());
        match installed {
            _ if entry.needs_newer_app() => DownloadState::NeedsApp,
            None => DownloadState::Available,
            Some(version) if version != entry.version => DownloadState::Update,
            Some(_) => DownloadState::Installed,
        }
    }

    fn installed_path(&self, entry: &DictEntry) -> PathBuf {
        match entry.target().install {
            Install::Qjz { dest, .. }
            | Install::File { dest }
            | Install::Archive {
                install_dir: dest, ..
            } => self.dir.join(dest),
        }
    }
}
