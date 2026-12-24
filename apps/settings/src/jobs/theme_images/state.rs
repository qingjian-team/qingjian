//! 几条取图线程共用的状态：各张图到哪一步了、还排着哪些。

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bamboo_slip::Waker;
use qingjian_download::{DownloadError, Repo, fetch_small};
use qingjian_render::{Pixmap, decode_raster};

pub(super) enum Slot {
    Loading,

    Ready(Arc<Pixmap>),

    Failed,
}

pub(super) struct Request {
    /// 缓存用的名字，见 [`super::ThemeImages`]。
    pub(super) name: String,

    /// 仓库里的路径。
    pub(super) path: String,

    pub(super) cached: Option<PathBuf>,
}

#[derive(Default)]
pub(super) struct State {
    pub(super) slots: HashMap<String, Slot>,

    pub(super) queue: VecDeque<Request>,

    /// 正在跑的线程数。
    pub(super) workers: usize,
}

/// 一条线程：排着的取完就退出。
pub(super) fn work(state: &Mutex<State>, waker: Option<&Waker>) {
    loop {
        let request = {
            let Ok(mut state) = state.lock() else { return };
            match state.queue.pop_front() {
                Some(request) => request,
                None => {
                    state.workers -= 1;
                    return;
                }
            }
        };
        let slot = load(&request).map_or(Slot::Failed, |pixmap| Slot::Ready(Arc::new(pixmap)));
        if let Ok(mut state) = state.lock() {
            state.slots.insert(request.name, slot);
        }
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// 缓存里有且解得开就用，没有再下。
fn load(request: &Request) -> Option<Pixmap> {
    let decode = |bytes: &[u8]| {
        decode_raster(&request.path, bytes)
            .map_err(|problem| DownloadError::UnpackFailed(problem.to_owned()))
    };
    if let Some(pixmap) = request
        .cached
        .as_ref()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| decode(&bytes).ok())
    {
        return Some(pixmap);
    }
    let urls = Repo::Themes.raw_urls(&request.path);
    match fetch_small(urls, |bytes| Ok((decode(bytes)?, bytes.to_vec()))) {
        Ok((pixmap, bytes)) => {
            if let Some(path) = &request.cached
                && let Err(error) = save(path, &bytes)
            {
                tracing::warn!(name = request.name, %error, "theme image not cached");
            }
            Some(pixmap)
        }
        Err(error) => {
            tracing::warn!(name = request.name, %error, "theme image not fetched");
            None
        }
    }
}

/// 写临时文件再改名，不留半截的图。
fn save(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)
}
