//! 下载与取清单为什么没成；界面上的话由各端按自己的界面语言写，这里的英文只进日志。

/// 带的字符串是底层错误的原文（系统或库给的），界面上接在说明后面。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DownloadError {
    #[error("no data directory")]
    NoDataDir,

    #[error("download could not start: {0}")]
    CantStart(String),

    #[error("download thread not started: {0}")]
    NoThread(String),

    #[error("work directory not created: {0}")]
    CantCreateDir(String),

    #[error("download not written: {0}")]
    CantWrite(String),

    #[error("checksum mismatch in {name}")]
    BadChecksum { name: String },

    #[error("archive checksum mismatch")]
    BadArchive,

    #[error("manifest is for another release")]
    WrongManifest,

    #[error("manifest sizes do not add up")]
    ManifestSize,

    #[error("manifest unreadable: {0}")]
    BadManifest(String),

    #[error("manifest is unsigned")]
    UnsignedManifest,

    #[error("manifest signature does not match its content")]
    UntrustedSignature,

    #[error("manifest signature is not a base64 64-byte ed25519 signature")]
    MalformedSignature,

    #[error("server unreachable")]
    Unreachable,

    #[error("manifest or index too large")]
    ManifestTooLarge,

    #[error("part larger than the manifest says")]
    TooLarge,

    #[error("timed out")]
    Timeout,

    #[error("server answered {0}")]
    Status(u16),

    #[error("network error: {0}")]
    Network(String),

    #[error("install directory not created: {0}")]
    CantCreateInstallDir(String),

    #[error("unpack failed: {0}")]
    UnpackFailed(String),

    #[error("download not opened: {0}")]
    CantOpen(String),

    #[error("archive lacks the expected directory")]
    NoArchiveDir,

    #[error("old copy not moved aside: {0}")]
    CantMoveOld(String),

    #[error("not installed: {0}")]
    CantInstall(String),

    #[error("index unreadable: {0}")]
    BadIndex(String),

    #[error("index format newer than this app")]
    IndexTooNew,

    #[error("cancelled")]
    Cancelled,
}
