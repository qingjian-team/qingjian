//! OpenAI 兼容聊天客户端：按 [`ChatPolicy`] 发请求，被拒时照它改写重发；收发之外的规则都在 [`crate::chat`]。

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_openai::Client;
use async_openai::config::OpenAIConfig;
use async_openai::middleware::ReqwestService;
use qingjian_core::PredictionRequest;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

use crate::chat::{ApiFailure, ChatAttempt, ChatPolicy, extra_headers};
use crate::config::PredictConfig;
use crate::error::PredictError;
use crate::prompt::{self, Reply};
use crate::usage::ApiUsageStats;

/// OpenAI 兼容聊天接口的封装：一个请求进、若干联想条目出。克隆出的客户端共用同一份 [`ChatPolicy`]。
#[derive(Clone)]
pub struct ChatClient {
    /// 底层客户端。
    client: Client<OpenAIConfig>,

    /// 超时。
    timeout: Duration,

    /// 请求规则，记着这个服务拒过的参数与回复格式。
    policy: Arc<ChatPolicy>,

    /// 壳选择累计用量的本机文件；None 时保持原有无统计行为。
    usage_path: Option<PathBuf>,
}

impl ChatClient {
    pub fn new(config: &PredictConfig, api_key: String) -> Self {
        install_crypto_provider();
        let openai = OpenAIConfig::new()
            .with_api_base(config.base_url.trim_end_matches('/'))
            .with_api_key(api_key);
        Self {
            client: Client::with_config(openai)
                .with_http_service(ReqwestService::new(http_client(&config.base_url))),
            timeout: Duration::from_millis(config.timeout_ms),
            policy: Arc::new(ChatPolicy::for_config(config)),
            usage_path: None,
        }
    }

    pub fn with_usage(mut self, path: Option<PathBuf>) -> Self {
        self.usage_path = path;
        self
    }

    pub fn policy(&self) -> &ChatPolicy {
        &self.policy
    }

    pub async fn complete(&self, request: &PredictionRequest) -> Result<Reply, PredictError> {
        tracing::debug!(sequence = request.sequence, user = %prompt::user_prompt(request), "Prediction request");
        let content = self.chat(self.policy.prediction(request)).await?;
        Ok(prompt::parse_reply(&content, request))
    }

    /// 发一次请求，接口拒了就照 [`ChatPolicy::retry`] 改写重发，返回正文。联想、释义、翻译、测试连接共用。
    pub async fn chat(&self, mut attempt: ChatAttempt) -> Result<String, PredictError> {
        loop {
            match self.send(attempt.body()).await {
                Ok(raw) => return Ok(self.policy.content(&raw)?),
                Err(PredictError::Api(error))
                    if self.policy.retry(&mut attempt, &ApiFailure::from(&error)) => {}
                Err(error) => return Err(error),
            }
        }
    }

    /// 发一次请求，返回原始 JSON。
    async fn send(&self, body: &serde_json::Value) -> Result<serde_json::Value, PredictError> {
        if let Some(path) = &self.usage_path {
            ApiUsageStats::record_request(path);
        }
        let response =
            tokio::time::timeout(self.timeout, self.client.chat().create_byot(body.clone()))
                .await
                .map_err(|_| PredictError::Timeout(self.timeout.as_millis() as u64))
                .and_then(|result| result.map_err(PredictError::from));
        if let Some(path) = &self.usage_path {
            ApiUsageStats::record_response(path, response.as_ref().ok());
        }
        response
    }
}

/// 按接口地址决定 HTTP 客户端：要额外请求头的服务（OpenCode 的会话头）带上，其他服务用默认客户端。
/// 头装不上（理论上不会）就退回默认客户端，请求照发，让服务端的报错说明问题。
fn http_client(base_url: &str) -> reqwest::Client {
    let builder = client_builder();
    let mut headers = HeaderMap::new();
    for (name, value) in extra_headers(base_url) {
        if let Ok(value) = HeaderValue::from_str(&value) {
            headers.insert(HeaderName::from_static(name), value);
        }
    }
    let builder = if headers.is_empty() {
        builder
    } else {
        builder.default_headers(headers)
    };
    builder.build().unwrap_or_default()
}

/// 只开 `rustls` 时，进程级的缺省加密实现要先装上：async-openai 的 `Client::with_config` 会先建一个缺省的 reqwest Client
/// （之后才换成 [`http_client`] 那个），reqwest 在 `rustls-no-provider` 下找不到缺省实现就 panic。装过再装返回 Err，忽略。
#[cfg(all(feature = "rustls", not(feature = "native-tls")))]
fn install_crypto_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

#[cfg(feature = "native-tls")]
fn install_crypto_provider() {}

/// 桌面用系统 TLS，reqwest 缺省就是。
#[cfg(feature = "native-tls")]
fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
}

/// 只开 `rustls` 时（安卓）：ring 做加密、内置 Mozilla 根证书验服务端，不碰平台证书库（那要 Java 侧组件）。
#[cfg(all(feature = "rustls", not(feature = "native-tls")))]
fn client_builder() -> reqwest::ClientBuilder {
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map(|config| config.with_root_certificates(roots).with_no_client_auth());
    match builder {
        Ok(tls) => reqwest::Client::builder().tls_backend_preconfigured(tls),
        Err(error) => {
            tracing::error!(%error, "rustls 配置失败");
            reqwest::Client::builder()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 真发一个请求到本地端口，看 OpenCode 客户端带了会话头、默认客户端没带。
    #[test]
    fn opencode_client_sends_the_session_header() {
        let expected = extra_headers("https://opencode.ai/zen/go/v1")[0].1.clone();
        assert_eq!(
            header_seen_by_server(http_client("https://opencode.ai/zen/go/v1")),
            Some(expected)
        );
        assert_eq!(
            header_seen_by_server(http_client("https://api.deepseek.com")),
            None
        );
    }

    /// 起一个只答一次的 HTTP 服务，返回请求里 `x-opencode-session` 的值。
    fn header_seen_by_server(client: reqwest::Client) -> Option<String> {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut header = None;
            for line in BufReader::new(&stream).lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("x-opencode-session")
                {
                    header = Some(value.trim().to_owned());
                }
            }
            stream
                .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                .unwrap();
            header
        });
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async { client.get(&url).send().await.unwrap() });
        server.join().unwrap()
    }
}
