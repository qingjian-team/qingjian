//! 后台下载任务的登记处。

use crate::host::store::downloads::download_error_code;
use crate::host::store::downloads::item::DownloadItem;
use crate::host::store::downloads::page::DownloadPage;
use crate::host::store::downloads::request::DownloadRequest;
use crate::host::store::downloads::state::DownloadState;
use qingjian_download::dicts::{DictEntry, DictIndex};
use qingjian_download::{Downloads, Install, Item, Stage, Status};
use qingjian_format::{Container, Kind};
use std::path::PathBuf;

pub(in crate::host::store) struct DownloadCenter {
    pub(in crate::host::store) dir: PathBuf,
    pub(in crate::host::store) downloads: Downloads,
    pub(in crate::host::store) index: DictIndex,
}

impl DownloadCenter {
    pub(in crate::host::store) fn new(dir: PathBuf) -> Self {
        Self {
            downloads: Downloads::new(Some(dir.clone())),
            index: DictIndex::new(Some(dir.clone())),
            dir,
        }
    }

    pub(in crate::host::store) fn handle(&mut self, request: &DownloadRequest) -> DownloadPage {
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
            let _ = std::fs::remove_file(self.installed_path(&entry));
        }
        let mut installed = Vec::new();
        while let Some(item) = self.downloads.finished() {
            let Item::Dict(id) = item else { continue };
            installed.push(id);
        }
        let index = self.index.state();
        let (status, error) = match &index.status {
            Status::Idle => ("idle", String::new()),
            Status::Loading => ("loading", String::new()),
            Status::Fetched => ("fetched", String::new()),
            Status::Failed(err) => ("failed", download_error_code(err).to_owned()),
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

    pub(in crate::host::store) fn item(&self, entry: &DictEntry) -> DownloadItem {
        let (mut done, mut total, mut error) = (0, 0, String::new());
        let state = match self.downloads.stage_of(&Item::Dict(entry.id.clone())) {
            Some(Stage::Queued) => DownloadState::Queued,
            Some(Stage::Downloading { done: d, total: t }) => {
                (done, total) = (d, t);
                DownloadState::Downloading
            }
            Some(Stage::Installing) => DownloadState::Installing,
            Some(Stage::Failed(reason)) => {
                error = download_error_code(&reason).to_owned();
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

    pub(in crate::host::store) fn installed_state(&self, entry: &DictEntry) -> DownloadState {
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

    pub(in crate::host::store) fn installed_path(&self, entry: &DictEntry) -> PathBuf {
        match entry.target().install {
            Install::Qjz { dest, .. }
            | Install::File { dest }
            | Install::Archive {
                install_dir: dest, ..
            } => self.dir.join(dest),
        }
    }
}
