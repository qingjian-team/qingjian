//! 导入支持的方案种类。

use serde::Serialize;

/// 支持导入的方案种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SchemeKind {
    /// 自定义双拼方案。
    Shuangpin,

    /// 自定义形码方案。
    Code,
}

impl SchemeKind {
    /// 与 `scheme.toml` 的 `type` 字段一致的写法。
    pub const fn key(self) -> &'static str {
        match self {
            Self::Shuangpin => "shuangpin",
            Self::Code => "code",
        }
    }
}
