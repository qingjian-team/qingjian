//! 方案导入与移除的错误类型。

use thiserror::Error;

/// 导入或移除自定义方案失败。
#[derive(Debug, Error)]
pub enum SchemeImportError {
    /// 找不到 `scheme.toml`。
    #[error("missing scheme.toml descriptor")]
    MissingDescriptor,

    /// `scheme.toml` 语法或字段不合法。
    #[error("invalid scheme.toml: {0}")]
    InvalidDescriptor(String),

    /// 不支持的方案种类（例如辅码或未知类型）。
    #[error("unsupported scheme type: {0}")]
    UnsupportedKind(String),

    /// 双拼方案键位校验失败。
    #[error("invalid shuangpin scheme: {0}")]
    InvalidShuangpin(String),

    /// 形码方案缺少码表文件。
    #[error("missing code scheme table file")]
    MissingTable,

    /// 形码方案 `table` 字段指向了越界或非法路径。
    #[error("invalid code table path: {0}")]
    InvalidTablePath(String),

    /// 码表解析失败。
    #[error("invalid code table: {0}")]
    InvalidTable(String),

    /// 码表里没有有效词条。
    #[error("code table contains no valid entries")]
    EmptyTable,

    /// 非法方案 id。
    #[error("invalid scheme id: {0}")]
    InvalidId(String),

    /// 要移除的用户方案不存在。
    #[error("scheme not found: {0}")]
    NotFound(String),

    /// 文件读写失败。
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
