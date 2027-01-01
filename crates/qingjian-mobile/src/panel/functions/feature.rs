//! 功能面板宫格里的一项功能。

/// 功能面板「常用功能」宫格内的功能项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionFeature {
    Emoji,
    Symbols,
    Keyboards,
    Traditional,
    LeftThumb,
    Resize,
    Toolbar,
    SwitchInputMethod,
    Settings,

    /// 分离键盘快捷开关。
    SplitKeyboard,

    GameKeyboard,
}
