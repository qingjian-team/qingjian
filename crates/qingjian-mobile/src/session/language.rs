//! 移动端软键盘支持的输入语言（与 Android `service/input/Language.kt` 对齐）。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum InputLanguage {
    /// 中文（拼音 / 九宫格 / 十四键 / 双拼 / 五笔 / 注音）。
    #[default]
    Chinese,

    /// 英文（QWERTY 直出或英文候选）。
    English,

    /// 日语罗马音（经 `qingjian_core::RomajiComposer` 转平/片假名）。
    Japanese,
}

impl InputLanguage {
    /// 全部可选输入语言列表（用于中英键长按竖排选择气泡）。
    pub const ALL: [Self; 3] = [Self::Chinese, Self::English, Self::Japanese];

    /// 键帽上显示的简称（如「中」「英」「日」）。
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Chinese => "中",
            Self::English => "英",
            Self::Japanese => "日",
        }
    }

    /// 长按语言选择气泡里展示的完整名称。
    pub const fn title(self) -> &'static str {
        match self {
            Self::Chinese => "中文",
            Self::English => "English",
            Self::Japanese => "日本語",
        }
    }

    /// 从 FFI / JNI 整数编码还原（越界回退中文）。
    pub const fn from_raw(raw: u8) -> Self {
        match raw {
            0 => Self::Chinese,
            1 => Self::English,
            2 => Self::Japanese,
            _ => Self::Chinese,
        }
    }

    /// 转成稳定的 FFI / JNI 整数编码。
    pub const fn as_raw(self) -> u8 {
        match self {
            Self::Chinese => 0,
            Self::English => 1,
            Self::Japanese => 2,
        }
    }

    /// 按名称解析（兼容 Android `Language.name`：`CHINESE` / `ENGLISH` / `JAPANESE`）。
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_uppercase().as_str() {
            "CHINESE" | "ZH" => Some(Self::Chinese),
            "ENGLISH" | "EN" => Some(Self::English),
            "JAPANESE" | "JA" => Some(Self::Japanese),
            _ => None,
        }
    }

    /// 转为宿主持久化键名（与安卓 `Language.name` 一致）。
    pub const fn setting_value(self) -> &'static str {
        match self {
            Self::Chinese => "CHINESE",
            Self::English => "ENGLISH",
            Self::Japanese => "JAPANESE",
        }
    }
}
