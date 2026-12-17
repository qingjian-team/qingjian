//! 移动端输入法核心的错误类型。

use bamboo_slip::RenderError;
use qingjian_dictionary::DictionaryError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MobileError {
    /// 词库文件打开或解析失败。
    #[error("failed to load dictionary: {0}")]
    Dictionary(#[from] DictionaryError),

    /// 画布或字体渲染失败。
    #[error("failed to render mobile keyboard: {0}")]
    Render(#[from] RenderError),

    /// 传入了非法的画布尺寸或缩放参数。
    #[error("invalid mobile surface size: {width}x{height}")]
    InvalidSurfaceSize { width: u32, height: u32 },
}
