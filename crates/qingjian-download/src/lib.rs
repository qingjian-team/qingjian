//! 从词库仓库（`qingjian-dicts`）、模型仓库（`qingjian-models`）与主题仓库（`qingjian-themes`）下载：
//! 取仓库根的清单 `index.json`（[`RemoteIndex`]），按 Release 里的 `manifest.json` 分块下载、逐块与整包核对 SHA-256，
//! 再装进下载目录（[`Install`]）。在自己的线程里下，一次只下一个、别的排队（[`Downloads`]），进度放在共享的槽里，有变化调 [`Notify`]。
//!
//! 青简自己的安装包另走一条（[`PackageDownload`]）：一整个文件，大小与校验值由检查更新给。
//!
//! 桌面设置程序与安卓共用这一套；文案不在这里，错误是 [`DownloadError`]，各端按自己的界面语言翻。
//! 下载目录各端自己定：桌面是用户目录的 `downloads/`，安卓是学习数据目录下的 `downloads/`；下面的 `dicts/`、`glossaries/`、`models/` 与输入法读的同一处。

// 两个 TLS 特性同时开时（工作区一起编：桌面缺省 native-tls，安卓开 rustls）用的是系统 TLS，根证书表只在只开 rustls 时用上
#[cfg(feature = "rustls")]
use webpki_roots as _;

mod author;
pub mod dicts;
mod downloads;
mod error;
mod fetch;
mod http;
mod install;
mod item;
mod manifest;
mod package;
mod path;
mod remote_index;
mod repo;
mod shared;
mod stage;
mod target;
pub mod themes;

pub use author::{Author, is_safe_link};
pub use downloads::Downloads;
pub use error::DownloadError;
pub use fetch::fetch_small;
pub use http::client_builder;
pub use install::{Install, RELEASE_TAG_FILE};
pub use item::Item;
pub use package::{Package, PackageDownload};
pub use path::{is_safe_name, is_safe_rel_path};
pub use remote_index::{IndexState, Listing, RemoteIndex, Status};
pub use repo::Repo;
pub use stage::Stage;
pub use target::Target;

/// 有变化时叫一声（桌面叫醒设置窗口；安卓不用，界面自己隔一会儿来取）。
pub type Notify = std::sync::Arc<dyn Fn() + Send + Sync>;
