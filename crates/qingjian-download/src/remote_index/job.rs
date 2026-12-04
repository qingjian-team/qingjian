//! 取清单的后台任务：在自己的线程里取，取到了写缓存，取完调 [`Notify`]。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use super::{IndexState, Listing, Status};

use crate::{Notify, fetch_small};

pub struct RemoteIndex<T> {
    /// 缓存 `index.json` 的目录；没有时不读也不写缓存。
    cache_dir: Option<PathBuf>,

    state: Arc<Mutex<IndexState<T>>>,

    /// 后台线程取完时置上，`take_finished` 收一次。
    finished: Arc<AtomicBool>,
}

impl<T: Listing> RemoteIndex<T> {
    /// 先读上次缓存的那份，取到新的之前就能列出来；没有缓存时用 [`Listing::fallback`]。
    pub fn new(cache_dir: Option<PathBuf>) -> Self {
        let mut state = IndexState {
            items: T::fallback(),
            ..IndexState::default()
        };
        let cache = cache_dir.as_deref().map(|dir| dir.join(T::CACHE_FILE));
        if let Some(path) = cache
            && let Ok(bytes) = std::fs::read(&path)
            && let Ok(items) = T::parse(&bytes)
            && T::prefer_cache(&items, &state.items)
        {
            state.items = items;
            state.fetched_at = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok();
        }
        Self {
            cache_dir,
            state: Arc::new(Mutex::new(state)),
            finished: Arc::default(),
        }
    }

    pub fn state(&self) -> IndexState<T> {
        self.state
            .lock()
            .map(|state| state.clone())
            .unwrap_or_default()
    }

    /// 手上清单里的一条。
    pub fn entry(&self, id: &str) -> Option<T> {
        self.state()
            .items
            .into_iter()
            .find(|entry| entry.id() == id)
    }

    pub fn start(&mut self, notify: Option<Notify>) {
        {
            let Ok(mut state) = self.state.lock() else {
                return;
            };
            if state.status == Status::Loading {
                return;
            }
            state.status = Status::Loading;
        }
        let state = Arc::clone(&self.state);
        let finished = Arc::clone(&self.finished);
        let cache = self.cache_dir.as_deref().map(|dir| dir.join(T::CACHE_FILE));
        std::thread::spawn(move || {
            let urls = T::REPO
                .raw_hosts()
                .into_iter()
                .map(|host| format!("{host}/index.json"))
                .collect();
            let result = fetch_small(urls, |bytes| {
                T::parse(bytes).map(|items| (items, bytes.to_vec()))
            });
            if let Ok(mut slot) = state.lock() {
                match result {
                    Ok((items, bytes)) => {
                        tracing::info!(what = T::WHAT, count = items.len(), "index fetched");
                        if let Some(path) = &cache {
                            save_cache::<T>(path, &bytes);
                        }
                        slot.items = items;
                        slot.fetched_at = Some(SystemTime::now());
                        slot.status = Status::Fetched;
                    }
                    Err(error) => {
                        tracing::warn!(what = T::WHAT, %error, "index not fetched");
                        slot.status = Status::Failed(error);
                    }
                }
            }
            finished.store(true, Ordering::Relaxed);
            if let Some(notify) = notify {
                notify();
            }
        });
    }

    /// 后台取完了没有（取完后只返回一次 `true`），界面据此重画。
    pub fn take_finished(&self) -> bool {
        self.finished.swap(false, Ordering::Relaxed)
    }
}

/// 写临时文件再改名，半截的缓存不会留下；缓存目录还没有时先建（安卓的下载目录要等第一次下载才有）。
fn save_cache<T: Listing>(path: &Path, bytes: &[u8]) {
    let part = path.with_extension("json.part");
    let saved = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&part, bytes))
        .and_then(|()| std::fs::rename(&part, path));
    if let Err(error) = saved {
        tracing::warn!(what = T::WHAT, path = %path.display(), %error, "index cache not saved");
        let _ = std::fs::remove_file(&part);
    }
}
