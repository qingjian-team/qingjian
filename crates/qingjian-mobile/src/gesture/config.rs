//! 手势与交互开关配置（与 Android `Settings` 中的手势选项一一对应）。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GestureConfig {
    /// 在字母/并键上往上一划输出角标符号（缺省开）。
    pub flick_symbols: bool,

    /// 非组句时在 z / x / c / v 上往下划执行全选 / 剪切 / 复制 / 粘贴（缺省关，#948）。
    pub flick_down_edit: bool,

    /// 在删除键上往上一划清空组句或光标前文字（缺省开）。
    pub flick_clear: bool,

    /// 在删除键上往下划删掉光标前的整行（缺省关）。
    pub flick_delete_line: bool,

    /// 在删除键上往左划删一词，按住往左拖逐格删词、往回滑逐格放回（缺省关）。
    pub flick_delete_word: bool,

    /// 拖删时中文逐字开关：组句里开=退一个音节、关=退一个字母；已上屏汉字总是一格一字（缺省关）。
    pub flick_delete_by_char_chinese: bool,

    /// 拖删时英文与数字逐字开关：开=退一个字符、关=退一个整词（缺省关）。
    pub flick_delete_by_char_english: bool,

    /// 按住空格左右滑动逐字移动光标（缺省开）。
    pub space_cursor: bool,

    /// 全键盘拼音与英文键盘上启用滑行输入（缺省关）。
    pub swipe_input: bool,

    /// 字母键长按气泡默认高亮大写字母而非角标符号（缺省关）。
    pub long_press_upper: bool,

    /// 按住空格不动 400ms 启动语音输入（缺省关）。
    pub voice_hold_space: bool,
}

impl Default for GestureConfig {
    fn default() -> Self {
        Self {
            flick_symbols: true,
            flick_down_edit: false,
            flick_clear: true,
            flick_delete_line: false,
            flick_delete_word: false,
            flick_delete_by_char_chinese: false,
            flick_delete_by_char_english: false,
            space_cursor: true,
            swipe_input: false,
            long_press_upper: false,
            voice_hold_space: false,
        }
    }
}
