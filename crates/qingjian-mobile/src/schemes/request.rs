//! 方案管理接口请求参数。

use serde::Deserialize;

/// 方案管理的请求（iOS 走 `qj_host_schemes_json`，Android 走 `Native.schemes`，都是这份 JSON）。
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SchemeRequest {
    /// 要导入的 `.toml` 文件或方案目录路径。
    pub import: Option<String>,

    /// 可选的方案 id 建议（如原始压缩包文件名）。
    pub id_hint: Option<String>,

    /// 要移除的用户方案 id。
    pub remove: Option<String>,
}
