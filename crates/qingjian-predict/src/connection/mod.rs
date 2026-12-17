//! 偏好设置「测试连接」：起线程发一条最小请求（`ConnectionTest`），结果是 `ConnectionReport`。

pub(crate) mod prompt;
#[cfg(feature = "network")]
mod report;
#[cfg(feature = "network")]
mod test;

#[cfg(feature = "network")]
pub use report::ConnectionReport;
#[cfg(feature = "network")]
pub use test::ConnectionTest;
