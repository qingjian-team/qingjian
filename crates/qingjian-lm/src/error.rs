use thiserror::Error;

#[derive(Debug, Error)]
pub enum LmError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("language model file: {0}")]
    Container(#[from] qingjian_format::FormatError),

    #[error("corrupt language model file: {0}")]
    Corrupt(&'static str),
}
