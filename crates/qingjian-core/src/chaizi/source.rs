//! 拆字表与笔顺表从哪个目录来：第一次用到才读，没装就是空的。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use super::table::ChaiziTable;

/// 拆字表文件名。
const CHAIZI_FILE: &str = "chaizi.tsv";

/// 笔顺表文件名。
const STROKE_FILE: &str = "stroke-order.tsv";

/// 读好的表，按目录记着。表里的切片都借自文件全文，读一次就留到进程结束；手机键盘会反复重建
/// `Engine`，同一个目录只留一份。
static LOADED: Mutex<Vec<(PathBuf, &'static ChaiziTable)>> = Mutex::new(Vec::new());

/// 放 `chaizi.tsv` 与 `stroke-order.tsv` 的目录；缺哪份，哪一半找字不出结果。
#[derive(Debug, Default)]
pub(crate) struct CharTables {
    dir: Option<PathBuf>,

    /// 第一次用到时读的结果。
    table: OnceLock<Option<&'static ChaiziTable>>,
}

impl CharTables {
    pub(crate) fn in_dir(dir: PathBuf) -> Self {
        Self {
            dir: Some(dir),
            table: OnceLock::new(),
        }
    }

    /// 两张表；一份都没有时是 `None`。
    pub(crate) fn get(&self) -> Option<&'static ChaiziTable> {
        *self
            .table
            .get_or_init(|| self.dir.as_deref().and_then(load))
    }
}

fn load(dir: &Path) -> Option<&'static ChaiziTable> {
    let mut loaded = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, table)) = loaded.iter().find(|(known, _)| known == dir) {
        return Some(table);
    }
    let chaizi = read(&dir.join(CHAIZI_FILE));
    let strokes = read(&dir.join(STROKE_FILE));
    if chaizi.is_none() && strokes.is_none() {
        return None;
    }
    let leak = |text: Option<String>| -> &'static str {
        text.map_or("", |text| Box::leak(text.into_boxed_str()))
    };
    let table: &'static ChaiziTable = Box::leak(Box::new(ChaiziTable::parse(
        leak(chaizi),
        leak(strokes),
        include_str!("../../data/parts.tsv"),
    )));
    loaded.push((dir.to_owned(), table));
    Some(table)
}

fn read(path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            tracing::info!(path = %path.display(), bytes = text.len(), "character table loaded");
            Some(text)
        }
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "character table unreadable");
            None
        }
    }
}
