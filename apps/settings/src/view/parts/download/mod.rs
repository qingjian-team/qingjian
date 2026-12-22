//! 下载项（模型、词库、释义表）画在 bamboo-slip 的 [`bamboo_slip::DownloadRow`] 上，这里只把设置程序的东西翻过去：
//! 下载任务的状态（[`DownloadStatus`]）、按界面语言的按钮文字（[`labels`]），以及大小的写法。

mod status;

pub use status::DownloadStatus;

use bamboo_slip::DownloadLabels;

use crate::i18n::tr;

pub fn labels() -> DownloadLabels<'static> {
    DownloadLabels {
        download: tr("experimental.download"),
        cancel: tr("experimental.cancel"),
        installing: tr("experimental.installing"),
        retry: tr("experimental.retry"),
        delete: tr("experimental.delete"),
        delete_confirm: tr("experimental.delete_confirm"),
        update: tr("dictionaries.update"),
        installed: tr("dictionaries.installed"),
        blocked: tr("dictionaries.needs_newer_app"),
    }
}

/// 下载进度与词库大小的写法：不到 0.1 MB 用 KB，10 MB 以下留一位小数。
pub fn megabytes(bytes: u64) -> String {
    if bytes < 100_000 {
        let kb = if bytes == 0 {
            0
        } else {
            ((bytes as f64 / 1_000.0).round() as u64).max(1)
        };
        return format!("{kb} KB");
    }
    let megabytes = bytes as f64 / 1_000_000.0;
    if megabytes < 10.0 {
        format!("{megabytes:.1} MB")
    } else {
        format!("{megabytes:.0} MB")
    }
}

#[cfg(test)]
mod tests {
    use super::megabytes;

    #[test]
    fn small_sizes_render_in_kb() {
        assert_eq!(megabytes(0), "0 KB");
        assert_eq!(megabytes(420), "1 KB");
        assert_eq!(megabytes(48_200), "48 KB");
        assert_eq!(megabytes(99_999), "100 KB");
        assert_eq!(megabytes(100_000), "0.1 MB");
        assert_eq!(megabytes(1_250_000), "1.2 MB");
        assert_eq!(megabytes(12_400_000), "12 MB");
    }
}
