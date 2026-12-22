//! 文件的「戳」：修改时间与大小。没变就当内容没变，进页时不用重读。

use std::path::Path;
use std::time::SystemTime;

/// 文件不在或读不到时没有。
pub type FileStamp = Option<(SystemTime, u64)>;

pub fn file_stamp(path: &Path) -> FileStamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}
