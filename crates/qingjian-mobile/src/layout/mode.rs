//! 移动端软键盘的布局模式。

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum KeyboardMode {
    /// 26 键拼音全键盘（中/英共用，通过会话切换中英文模式）。
    #[default]
    Qwerty,

    /// 九宫格拼音键盘（左侧拼音/标点列 + 中间 3×3 数字键 + 右侧功能列）。
    NineKey,

    /// 数字与常用符号键盘。
    Numeric,

    /// 十四键并键拼音键盘（三排两两并键 + 分词键）。
    FourteenKey,

    /// 双拼全键盘（可选键面声韵母提示；按方案自动补 `;` 键或微软双拼 `;`/Shift 复用键）。
    Shuangpin,

    /// 86 五笔全键盘（可选五笔/拼音混输与空码清屏）。
    Wubi,

    /// 注音大千五排键盘（对照电脑大千键位，空格在一声缺失时补一声）。
    Zhuyin,

    /// 常用符号子页（中/英文各自对应快捷符号与数字排布，点「返回」或「ABC」回主布局）。
    Symbols,

    /// 笔画九宫格键盘（横竖撇点折 + 通配 + 分隔，左侧栏空闲标点、组字高频部首）。
    Stroke,
}

impl KeyboardMode {
    /// 从 FFI / JNI 整数编码还原布局模式（越界回退全键盘）。
    pub fn from_raw(raw: u8) -> Self {
        match raw {
            0 => Self::Qwerty,
            1 => Self::NineKey,
            2 => Self::Numeric,
            3 => Self::FourteenKey,
            4 => Self::Shuangpin,
            5 => Self::Wubi,
            6 => Self::Zhuyin,
            7 => Self::Symbols,
            8 => Self::Stroke,
            _ => Self::Qwerty,
        }
    }

    /// 转成稳定的 FFI / JNI 整数编码。
    pub fn as_raw(self) -> u8 {
        match self {
            Self::Qwerty => 0,
            Self::NineKey => 1,
            Self::Numeric => 2,
            Self::FourteenKey => 3,
            Self::Shuangpin => 4,
            Self::Wubi => 5,
            Self::Zhuyin => 6,
            Self::Symbols => 7,
            Self::Stroke => 8,
        }
    }

    /// 是否属于临时数字/符号子页（按「返回」时回到进入前的主输入布局）。
    pub fn is_temporary(self) -> bool {
        matches!(self, Self::Numeric | Self::Symbols)
    }

    /// 转为宿主持久化键名（与安卓 `Settings.Layout.name` 一致；临时数字/符号子页返回 `None`）。
    pub const fn setting_value(self) -> Option<&'static str> {
        match self {
            Self::Qwerty => Some("QWERTY"),
            Self::NineKey => Some("NINE_KEY"),
            Self::FourteenKey => Some("FOURTEEN_KEY"),
            Self::Shuangpin => Some("SHUANGPIN"),
            Self::Wubi => Some("WUBI"),
            Self::Zhuyin => Some("ZHUYIN"),
            Self::Stroke => Some("STROKE"),
            Self::Numeric | Self::Symbols => None,
        }
    }
}
