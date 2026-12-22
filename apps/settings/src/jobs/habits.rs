//! 后台先把输入习惯读好、列好：要打开参考词库反查读音，放在进页时做会卡一下。

use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

use qingjian_learning::{FrequencyLearner, HabitEntry};

use crate::library;

/// 读好的学习数据与列出的各条。
pub type Loaded = (FrequencyLearner, Vec<HabitEntry>);

#[derive(Default)]
pub struct HabitsJob {
    running: Option<JoinHandle<Option<Loaded>>>,
}

impl HabitsJob {
    pub fn start(&mut self, path: PathBuf) {
        self.running = Some(std::thread::spawn(move || load(&path)));
    }

    /// 取走读好的；还没读完就等它，没开始过或读不了为 `None`。
    pub fn take(&mut self) -> Option<Loaded> {
        self.running.take()?.join().ok().flatten()
    }
}

/// 读学习数据并列出各条；读不了时为 `None`。
pub fn load(path: &Path) -> Option<Loaded> {
    match FrequencyLearner::from_path(path) {
        Ok(learner) => {
            let entries = learner.list_habits(&library::reference_dictionaries());
            Some((learner, entries))
        }
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "failed to load typing habits");
            None
        }
    }
}
