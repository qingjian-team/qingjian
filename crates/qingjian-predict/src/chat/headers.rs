//! 个别服务要求的额外请求头。

use std::sync::LazyLock;

use crate::thinking_switch::host_of;

/// OpenCode Zen / Go 自 2026-09-06 起要求每个请求带这个头，值是同一会话内稳定的 ID，
/// 他们靠它把同一会话路由到同一上游复用 prompt 缓存，缺了直接 400。
const OPENCODE_SESSION_HEADER: &str = "x-opencode-session";

/// 本进程的会话 ID：输入法没有「会话」概念，一个进程算一个，进程内所有请求共用。
static SESSION_ID: LazyLock<String> = LazyLock::new(|| uuid::Uuid::new_v4().to_string());

/// 发往 `base_url` 的请求要额外带的头（名、值）；多数服务没有。
pub fn extra_headers(base_url: &str) -> Vec<(&'static str, String)> {
    if is_opencode(base_url) {
        vec![(OPENCODE_SESSION_HEADER, SESSION_ID.clone())]
    } else {
        Vec::new()
    }
}

/// 接口地址是否指向 OpenCode（`opencode.ai` 及其子域）。
fn is_opencode(base_url: &str) -> bool {
    host_of(base_url).is_some_and(|host| host == "opencode.ai" || host.ends_with(".opencode.ai"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opencode_is_recognized_by_host_only() {
        assert!(is_opencode("https://opencode.ai/zen/go/v1"));
        assert!(is_opencode("https://OpenCode.ai/zen/v1/"));
        assert!(is_opencode("https://api.opencode.ai/v1"));
        assert!(!is_opencode("https://api.deepseek.com"));
        assert!(!is_opencode("https://example.com/opencode.ai"));
        assert!(!is_opencode("not a url"));
    }

    #[test]
    fn session_header_is_stable_within_the_process() {
        let first = extra_headers("https://opencode.ai/zen/go/v1");
        assert_eq!(first, extra_headers("https://opencode.ai/zen/v1"));
        assert_eq!(first[0].0, OPENCODE_SESSION_HEADER);
        assert_eq!(first[0].1.len(), 36);
        assert!(extra_headers("https://api.deepseek.com").is_empty());
    }
}
