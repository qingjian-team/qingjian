//! 配置目录下各文件的读写：原子写回，写之前确认现有内容读得了。

use std::path::Path;

use crate::error::ConfigError;
use crate::i18n::tr_args;

/// 写回之前读现有内容：文件不存在是 `None`；读不了（不是 UTF-8、没权限）时报错，调用方不该接着覆盖它。
pub(super) fn read_existing(path: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(path) {
        Ok(source) => Ok(Some(source)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(tr_args(
            "data_file.unreadable",
            &[("path", &path.display()), ("error", &error)],
        )),
    }
}

pub(super) fn write_file(path: &Path, text: &str) -> Result<(), ConfigError> {
    let write = || {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        qingjian_core::storage::write_atomic_str(path, text)
    };
    write().map_err(|source| ConfigError::Write {
        path: path.to_owned(),
        source,
    })
}
