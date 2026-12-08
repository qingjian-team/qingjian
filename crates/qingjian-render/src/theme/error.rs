//! 主题文件读不进来。

#[derive(Debug, thiserror::Error)]
pub enum ThemeError {
    /// 读不到 `theme.json` 或某个显示面文件。
    #[error("cannot read theme file: {0}")]
    Io(#[from] std::io::Error),

    /// 不是合法的 JSON；`file` 是出错的文件名，行号、列号在 `source` 里。
    #[error("{file}: {source}")]
    Syntax {
        file: String,
        #[source]
        source: serde_json::Error,
    },

    /// JSON 合法但结构对不上（缺必填项、类型错）。`file` 是这一节所在的文件，`path` 是出错的键路径。
    #[error("{file}: {path}: {message}")]
    Invalid {
        file: String,
        path: String,
        message: String,
    },

    /// `extends` 指向的主题不存在。
    #[error("unknown base theme {id:?}")]
    UnknownBase { id: String },

    /// `extends` 链太长（多半是互相继承）。
    #[error("theme inheritance too deep at {id:?}")]
    TooDeep { id: String },
}
