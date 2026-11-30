//! 下载线程与界面共用的槽：线程写进度、界面读。

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::{Notify, Stage};

pub(crate) struct Shared {
    pub(crate) stage: Mutex<Stage>,

    pub(crate) cancel: AtomicBool,

    pub(crate) notify: Option<Notify>,
}

impl Shared {
    pub(crate) fn new(notify: Option<Notify>) -> Self {
        Self {
            stage: Mutex::new(Stage::Downloading { done: 0, total: 0 }),
            cancel: AtomicBool::new(false),
            notify,
        }
    }

    pub(crate) fn set(&self, stage: Stage) {
        if let Ok(mut slot) = self.stage.lock() {
            *slot = stage;
        }
        if let Some(notify) = &self.notify {
            notify();
        }
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}
