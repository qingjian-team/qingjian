use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout};

/// 文件头魔数。
pub const MAGIC: [u8; 8] = *b"QINGJIAN";

/// 当前格式版本。布局不兼容时加一，读旧版本的代码按需保留。
pub const FORMAT_VERSION: u16 = 1;

/// [`Header::reserved`] 第 0 字节的标志位：里面的拼音键已经规范化（没有 `lue`/`nue` 这类旧写法）。
///
/// 打开词库时据此跳过"全键扫一遍判断是否旧格式"的 O(全库) 检查；旧文件这一位是 0，仍走扫描。
pub const FLAG_KEYS_CANONICAL: u8 = 1 << 0;

/// 文件头，32 字节，紧跟着 `section_count` 条 [`crate::SectionEntry`]。
#[derive(Debug, Clone, Copy, FromBytes, IntoBytes, Immutable, KnownLayout)]
#[repr(C)]
pub struct Header {
    /// [`MAGIC`]。
    pub magic: [u8; 8],

    /// [`FORMAT_VERSION`]。
    pub version: u16,

    /// 数据种类，见 [`crate::Kind`]。
    pub kind: u16,

    /// 分节数。
    pub section_count: u32,

    /// 留给以后（校验和、标志位），现在全零。
    pub reserved: [u8; 16],
}

impl Header {
    pub const SIZE: usize = size_of::<Self>();
}
