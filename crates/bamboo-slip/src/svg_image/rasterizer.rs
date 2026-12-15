//! SVG 的栅格缓存与后台栅格。
//!
//! 拉伸填充要的尺寸不在缓存里、缓存里又有别的尺寸时，可以先拿最接近的那张拉伸顶上，准确尺寸交给后台线程画；
//! 画好后 [`ready`] 加一，舞台看到它变了就重画一帧。只有包在 [`provisional`] 里画的时候才允许这样顶，
//! 一次性出图、测试与九宫格都当场画，结果与时机无关。

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use resvg::usvg;
use tiny_skia::{Pixmap, Transform};

/// 栅格结果最多留几种尺寸：动画中途尺寸会变，旧的按先进先出丢掉。
const RASTER_CACHE: usize = 8;

/// 后台画完的次数，所有 SVG 共用。
static READY: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// 这个线程正在画的一帧允许先拿别的尺寸顶着时，记着顶了几次；`None` 是必须当场画。
    static INTERIM: Cell<Option<u32>> = const { Cell::new(None) };
}

/// 后台画完的次数：和出帧前记下的值不同，说明有临时图可以换成准确的了。
pub(crate) fn ready() -> u64 {
    READY.load(Ordering::Acquire)
}

/// 允许先顶着地跑 `paint`；返回它的结果和期间有没有画过临时图。
pub(crate) fn provisional<R>(paint: impl FnOnce() -> R) -> (R, bool) {
    let outer = INTERIM.replace(Some(0));
    let result = paint();
    let used = INTERIM.replace(outer).unwrap_or(0);
    if used > 0 {
        INTERIM.set(outer.map(|count| count + used));
    }
    (result, used > 0)
}

/// 到现在为止这一帧画了几次临时图；比较前后两次，就知道中间那块画面能不能留作缓存。
pub(crate) fn interim_draws() -> u32 {
    INTERIM.get().unwrap_or(0)
}

/// 栅格到某个尺寸（像素宽高）的位图，新的在后。
type Rasters = Vec<((u32, u32), Arc<Pixmap>)>;

/// 后台要画的尺寸，新的在后、先画；最多留缓存那么多个，连续翻页时早就翻过去的尺寸不画。
#[derive(Default)]
struct Queue {
    wanted: Vec<(u32, u32)>,

    /// 后台线程还在跑。
    running: bool,
}

pub(super) struct Rasterizer {
    tree: usvg::Tree,

    rasters: Mutex<Rasters>,

    queue: Mutex<Queue>,
}

impl Rasterizer {
    pub(super) fn new(tree: usvg::Tree) -> Self {
        Self {
            tree,
            rasters: Mutex::new(Vec::new()),
            queue: Mutex::new(Queue::default()),
        }
    }

    pub(super) fn tree(&self) -> &usvg::Tree {
        &self.tree
    }

    /// 当场画（缓存里有就直接拿）；尺寸为 0 时为 `None`。
    pub(super) fn now(&self, size: (u32, u32)) -> Option<Arc<Pixmap>> {
        if let Some(pixmap) = self.cached(size) {
            return Some(pixmap);
        }
        let pixmap = self.render(size)?;
        Some(self.insert(size, pixmap))
    }

    /// 允许先顶着时，缓存没有这个尺寸就拿最接近的一张并在后台画准确的；否则同 [`Self::now`]。
    pub(super) fn soon(self: &Arc<Self>, size: (u32, u32)) -> Option<Arc<Pixmap>> {
        if size.0 == 0 || size.1 == 0 {
            return None;
        }
        if let Some(pixmap) = self.cached(size) {
            return Some(pixmap);
        }
        if INTERIM.get().is_some()
            && let Some(nearest) = self.nearest(size)
            && self.request(size)
        {
            INTERIM.set(INTERIM.get().map(|count| count + 1));
            return Some(nearest);
        }
        self.now(size)
    }

    fn rasters(&self) -> MutexGuard<'_, Rasters> {
        self.rasters
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn cached(&self, size: (u32, u32)) -> Option<Arc<Pixmap>> {
        let rasters = self.rasters();
        let found = rasters.iter().find(|(cached, _)| *cached == size);
        found.map(|(_, pixmap)| Arc::clone(pixmap))
    }

    /// 宽高差加起来最小的那张。
    fn nearest(&self, (width, height): (u32, u32)) -> Option<Arc<Pixmap>> {
        let rasters = self.rasters();
        let nearest = rasters
            .iter()
            .min_by_key(|((w, h), _)| w.abs_diff(width) + h.abs_diff(height));
        nearest.map(|(_, pixmap)| Arc::clone(pixmap))
    }

    fn render(&self, (width, height): (u32, u32)) -> Option<Pixmap> {
        let mut pixmap = Pixmap::new(width, height)?;
        let size = self.tree.size();
        let transform =
            Transform::from_scale(width as f32 / size.width(), height as f32 / size.height());
        resvg::render(&self.tree, transform, &mut pixmap.as_mut());
        Some(pixmap)
    }

    /// 放进缓存；别的线程先画好了同一尺寸就用那张。
    fn insert(&self, size: (u32, u32), pixmap: Pixmap) -> Arc<Pixmap> {
        let mut rasters = self.rasters();
        if let Some((_, cached)) = rasters.iter().find(|(cached, _)| *cached == size) {
            return Arc::clone(cached);
        }
        if rasters.len() >= RASTER_CACHE {
            rasters.remove(0);
        }
        let pixmap = Arc::new(pixmap);
        rasters.push((size, Arc::clone(&pixmap)));
        pixmap
    }

    /// 排进后台；起不了线程时返回 `false`，由调用方当场画。
    fn request(self: &Arc<Self>, size: (u32, u32)) -> bool {
        let mut queue = self.queue.lock().unwrap_or_else(|p| p.into_inner());
        queue.wanted.retain(|wanted| *wanted != size);
        queue.wanted.push(size);
        if queue.wanted.len() > RASTER_CACHE {
            queue.wanted.remove(0);
        }
        if queue.running {
            return true;
        }
        let rasterizer = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("svg-raster".into())
            .spawn(move || rasterizer.drain());
        queue.running = spawned.is_ok();
        if !queue.running {
            queue.wanted.clear();
        }
        queue.running
    }

    /// 后台线程：从最新要的尺寸画起，画完一个再取下一个，取空就退出。
    fn drain(&self) {
        loop {
            let size = {
                let mut queue = self.queue.lock().unwrap_or_else(|p| p.into_inner());
                match queue.wanted.pop() {
                    Some(size) => size,
                    None => {
                        queue.running = false;
                        return;
                    }
                }
            };
            if self.cached(size).is_none()
                && let Some(pixmap) = self.render(size)
            {
                self.insert(size, pixmap);
            }
            READY.fetch_add(1, Ordering::Release);
        }
    }
}
