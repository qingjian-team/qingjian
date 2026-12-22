//! 导出词库：在后台线程写 TSV（大词库不冻主线程）；Windows 上连同保存对话框一并放到后台线程
//! 并绑定主窗口句柄（[`ParentWindow`]），避开 `WndProc` 里同步弹 `IFileSaveDialog` 叠加同名覆盖
//! 二级确认框引发的卡死。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use bamboo_slip::{ParentWindow, Waker};

use crate::i18n::{tr, tr_args};
use crate::library;
use crate::stats::group_digits;

#[derive(Default)]
pub struct ExportJob {
    /// `None` 仍在跑；`Some(None)` 用户取消了保存框；`Some(Some(text))` 导出结果提示。
    result: Arc<Mutex<Option<Option<String>>>>,

    running: bool,
}

impl ExportJob {
    /// 启动一次词库导出；若已有导出进行中或用户取消返回 `false`。
    pub fn start(
        &mut self,
        stem: String,
        parent: Option<ParentWindow>,
        waker: Option<Waker>,
    ) -> bool {
        if self.running {
            return false;
        }
        let title = tr("library.export_title").to_owned();
        let file_name = format!("{stem}.tsv");
        let filter = tr("library.tsv_filter").to_owned();

        #[cfg(windows)]
        {
            self.running = true;
            let result = Arc::clone(&self.result);
            std::thread::spawn(move || {
                let mut dialog = rfd::FileDialog::new()
                    .set_title(&title)
                    .set_file_name(&file_name)
                    .add_filter(&filter, &["tsv"]);
                if let Some(parent) = parent.as_ref() {
                    dialog = dialog.set_parent(parent);
                }
                let outcome = dialog
                    .save_file()
                    .map(|target| export_and_format(&stem, target));
                if let Ok(mut slot) = result.lock() {
                    *slot = Some(outcome);
                }
                if let Some(waker) = waker {
                    waker.wake();
                }
            });
            true
        }

        #[cfg(not(windows))]
        {
            let mut dialog = rfd::FileDialog::new()
                .set_title(&title)
                .set_file_name(&file_name)
                .add_filter(&filter, &["tsv"]);
            if let Some(parent) = parent.as_ref() {
                dialog = dialog.set_parent(parent);
            }
            let Some(target) = dialog.save_file() else {
                return false;
            };
            self.running = true;
            let result = Arc::clone(&self.result);
            std::thread::spawn(move || {
                let outcome = Some(export_and_format(&stem, target));
                if let Ok(mut slot) = result.lock() {
                    *slot = Some(outcome);
                }
                if let Some(waker) = waker {
                    waker.wake();
                }
            });
            true
        }
    }

    pub fn finish(&mut self) -> Option<Option<String>> {
        let outcome = self.result.lock().ok()?.take()?;
        self.running = false;
        Some(outcome)
    }
}

fn export_and_format(stem: &str, target: PathBuf) -> String {
    match library::export_tsv(stem, &target) {
        Ok(count) => tr_args(
            "library.exported",
            &[
                ("n", &group_digits(count as u64)),
                ("path", &target.display()),
            ],
        ),
        Err(error) => error,
    }
}
