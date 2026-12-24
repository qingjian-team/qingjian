//! 在线主题的图片：列表的小封面与详情窗的截图。界面要到哪张才下哪张，后台线程取、解码，取到的存进缓存目录，
//! 文件名带 Release 标签，主题升了版本就是另一张。

mod fit;
mod state;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bamboo_slip::Waker;
use qingjian_download::themes::ThemeEntry;
use qingjian_render::Pixmap;

use fit::fit;
use state::{Request, Slot, State};

/// 同时取几张。
const WORKERS: usize = 4;

/// 一张图现在怎么样。
pub enum Picture {
    Loading,

    Ready(Arc<Pixmap>),

    Failed,
}

pub struct ThemeImages {
    /// 没有时不读也不写缓存。
    dir: Option<PathBuf>,

    waker: Option<Waker>,

    state: Arc<Mutex<State>>,

    /// 按要放的大小缩好的：（名字，宽，高）。
    fitted: HashMap<(String, u32, u32), Arc<Pixmap>>,
}

impl ThemeImages {
    pub fn new(cache: Option<PathBuf>) -> Self {
        Self {
            dir: cache.map(|dir| dir.join("theme-images")),
            waker: None,
            state: Arc::default(),
            fitted: HashMap::new(),
        }
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
    }

    /// 仓库里 `path` 这张图，等比缩到放得进 `size`（像素），不放大；还没有就排队去取，取到了叫醒窗口。
    pub fn get(&mut self, entry: &ThemeEntry, path: &str, size: (f32, f32)) -> Picture {
        let file = path.rsplit('/').next().unwrap_or(path);
        let name = format!("{}-{file}", entry.tag);
        let key = (name.clone(), size.0 as u32, size.1 as u32);
        if let Some(pixmap) = self.fitted.get(&key) {
            return Picture::Ready(Arc::clone(pixmap));
        }
        let Ok(mut state) = self.state.lock() else {
            return Picture::Failed;
        };
        match state.slots.get(&name) {
            Some(Slot::Ready(pixmap)) => {
                let pixmap = fit(pixmap, size);
                self.fitted.insert(key, Arc::clone(&pixmap));
                Picture::Ready(pixmap)
            }
            Some(Slot::Failed) => Picture::Failed,
            Some(Slot::Loading) => Picture::Loading,
            None => {
                state.slots.insert(name.clone(), Slot::Loading);
                state.queue.push_back(Request {
                    cached: self.dir.as_ref().map(|dir| dir.join(&name)),
                    path: path.to_owned(),
                    name,
                });
                if state.workers < WORKERS {
                    state.workers += 1;
                    let state = Arc::clone(&self.state);
                    let waker = self.waker.clone();
                    std::thread::spawn(move || state::work(&state, waker.as_ref()));
                }
                Picture::Loading
            }
        }
    }

    /// 离开这一页或重新取清单：放掉内存里的图，没取到的下次再取。正在取的留着。
    pub fn clear(&mut self) {
        self.fitted.clear();
        if let Ok(mut state) = self.state.lock() {
            state.slots.retain(|_, slot| matches!(slot, Slot::Loading));
        }
    }

    /// 清掉缓存目录里已经不在清单上的版本。
    pub fn prune(&self, entries: &[ThemeEntry]) {
        let Some(dir) = self
            .dir
            .as_ref()
            .and_then(|dir| std::fs::read_dir(dir).ok())
        else {
            return;
        };
        for file in dir.flatten() {
            let name = file.file_name();
            let name = name.to_string_lossy();
            let listed = entries.iter().any(|entry| {
                name.strip_prefix(&entry.tag)
                    .is_some_and(|rest| rest.starts_with('-'))
            });
            if !listed {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }
}
