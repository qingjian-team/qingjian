//! 「年号」页的状态：导入的文件在哪、现在能不能用。
//!
//! 表不随包（成型的年号表多按 CC BY-NC-SA 发布，与 GPL-3.0-or-later 不兼容），
//! 这里只负责把用户选的文件复制进用户目录并当场校验。

use std::path::PathBuf;

use crate::i18n::tr;

pub struct ReignState {
    path: PathBuf,
    status: String,
}

impl ReignState {
    pub fn new(path: PathBuf) -> Self {
        let mut state = Self {
            path,
            status: String::new(),
        };
        state.refresh();
        state
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    /// 页面上显示的那句话。
    pub fn status(&self) -> String {
        self.status.clone()
    }

    /// 重新读一遍表，算出条数；表坏了就把原因写在状态里。
    pub fn refresh(&mut self) {
        self.status = match std::fs::read_to_string(&self.path) {
            Ok(text) => match qingjian_core::shortcut::ReignTable::parse(&text) {
                Ok(table) => tr_args_rows(table.len()),
                Err(error) => format!("{}{error}", tr("reigns.bad")),
            },
            Err(_) => tr("reigns.none").to_string(),
        };
    }

    /// 把 `source` 复制成用户目录里的表，先校验再落盘。
    pub fn import(&mut self, source: &std::path::Path) {
        let text = match std::fs::read_to_string(source) {
            Ok(text) => text,
            Err(error) => {
                self.status = format!("{}{error}", tr("reigns.unreadable"));
                return;
            }
        };
        match qingjian_core::shortcut::ReignTable::parse(&text) {
            Ok(table) => {
                if let Some(dir) = self.path.parent()
                    && let Err(error) = std::fs::create_dir_all(dir)
                {
                    self.status = format!("{}{error}", tr("reigns.write_failed"));
                    return;
                }
                if let Err(error) = std::fs::write(&self.path, &text) {
                    self.status = format!("{}{error}", tr("reigns.write_failed"));
                    return;
                }
                self.status = tr_args_rows(table.len());
            }
            Err(error) => {
                self.status = format!("{}{error}", tr("reigns.rejected"));
            }
        }
    }

    /// 删掉用户目录里的表。
    pub fn remove(&mut self) {
        self.status = match std::fs::remove_file(&self.path) {
            Ok(()) => tr("reigns.removed").to_string(),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                tr("reigns.none").to_string()
            }
            Err(error) => format!("{}{error}", tr("reigns.remove_failed")),
        };
    }
}

fn tr_args_rows(rows: usize) -> String {
    crate::i18n::tr_args("reigns.count", &[("rows", &rows)])
}
