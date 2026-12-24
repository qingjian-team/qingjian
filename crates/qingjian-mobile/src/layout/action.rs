//! 按键语义动作：布局产出它，手势状态机与输入会话消费它。

use super::KeyboardMode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyAction {
    /// 字母键（小写 ASCII，Shift 态与中/英态由会话解释）；可选上滑角标文本。
    Letter {
        /// 字母小写字符。
        ch: char,

        /// 上滑时直接输出的角标字符或字符串。
        flick: Option<String>,
    },

    /// 九宫格数字键（`'1'`..=`'9'`，`'1'` 为分词符）。
    NineKeyDigit(char),

    /// 十四键并键（`code` 为并键首位大写字母，对应 `qingjian-core` `Keypad::Fourteen` 编码）。
    PairKey {
        /// 传给 Core 十四键解码器的大写键码（如 `'Q'`、`'E'`）。
        code: char,

        /// 上滑时直接输出的角标数字或符号。
        flick: Option<String>,
    },

    /// 十四键分词符（组句中推入 `'`）。
    Separator,

    /// 大千注音键（`code` 为对应电脑键盘 ASCII 键码，传给 Core `zhuyin_mode`）。
    ZhuyinKey(char),

    /// 笔画九宫格键（`code` 为 `h`/`s`/`p`/`n`/`z`/`?`/`'` 或标点 `:`/`;`，上滑/长按输出数字 `digit`）。
    StrokeKey {
        /// 笔画键码或标点半角字符。
        code: char,

        /// 上滑或长按输出的数字 `'1'`..=`'9'`。
        digit: char,
    },

    /// 微软双拼左下角 `;` / 上滑 Shift 复用键（点按输入 `;`，上滑切换 Shift）。
    SemicolonShift,

    /// 直接插入文本（数字键、符号、标点等）。
    Text(String),

    /// 中英文敏感标点（中文态经 Core 转全角或半角，英文态发半角）。
    Punct {
        /// 中文全角标点。
        full: char,

        /// 英文/半角标点。
        half: char,
    },

    /// Shift 大小写切换（支持单击单次大写、双击锁定）。
    Shift,

    /// 退格删除（支持长按连续删除）。
    Backspace,

    /// 九宫格重输（清空当前组句）。
    Clear,

    /// 空格（注音缺声调补一声、组句中上屏首选、非组句插入空格）。
    Space,

    /// 回车/发送/换行（组句中上屏原始输入，非组句换行）。
    Return,

    /// 中/英切换键。
    ToggleLanguage,

    /// 切换键盘布局模式。
    SwitchMode(KeyboardMode),

    /// 打开分类符号面板（中文底排「符」或英文符号页「更多」）。
    OpenSymbolsPanel,

    /// 从数字/符号子页返回进入前的主输入布局。
    ReturnToPrimary,

    /// 系统输入法切换地球键（iOS 审核硬要求，按 `needs_globe_key` 显示）。
    Globe,
}
