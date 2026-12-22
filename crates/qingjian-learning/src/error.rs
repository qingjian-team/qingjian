#[derive(Debug, thiserror::Error)]
pub enum LearningError {
    /// 学习数据文件读写失败（权限、坏盘一类；格式不对的行只跳过不报错）。
    #[error("failed to read or write user learning file: {0}")]
    Io(#[from] std::io::Error),

    /// `.qjz` 输入习惯导入导出容器读写或校验失败。
    #[error("failed to read or write learned habits archive: {0}")]
    Format(#[from] qingjian_format::FormatError),
}
