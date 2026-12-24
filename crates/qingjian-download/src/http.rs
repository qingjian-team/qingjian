//! 下载用的 HTTP 客户端：桌面走系统 TLS 与系统代理，安卓（只开 `rustls`）走 ring 加内置根证书。

use std::time::Duration;

use crate::DownloadError;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// 两次数据之间最多等这么久；整个下载不设上限，Gitee 限速时知意要一分多钟。
const READ_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) fn client() -> Result<reqwest::Client, DownloadError> {
    client_builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .user_agent(format!("qingjian/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|error| DownloadError::CantStart(error.to_string()))
}

/// 按平台配好 TLS 的客户端构造器；检查更新也用这一份。
#[cfg(feature = "native-tls")]
pub fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
}

/// 按平台配好 TLS 的客户端构造器；检查更新也用这一份。不碰平台证书库（安卓上那要 Java 侧组件）。
#[cfg(all(feature = "rustls", not(feature = "native-tls")))]
pub fn client_builder() -> reqwest::ClientBuilder {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map(|config| config.with_root_certificates(roots).with_no_client_auth());
    match config {
        Ok(tls) => reqwest::Client::builder().tls_backend_preconfigured(tls),
        Err(error) => {
            tracing::error!(%error, "rustls config failed");
            reqwest::Client::builder()
        }
    }
}
