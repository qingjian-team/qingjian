//! 非组句态工具栏按钮语义动作。

/// 非组句态工具栏按钮语义动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolbarAction {
    /// 左端固定入口：打开功能面板（常用功能 + 键盘设置）。
    Functions,

    /// 打开布局切换面板（全键盘 / 九宫格 / 十四键 / 双拼 / 五笔 / 注音）。
    LayoutPicker,

    /// 打开符号分类面板。
    Symbols,

    /// 打开 Emoji 表情分类面板。
    Emoji,

    /// 打开文字编辑板（方向键 / 选字 / 复制粘贴）。
    Edit,

    /// 切换简体 / 繁体输出。
    ToggleTraditional,

    /// 快捷切换分体键盘（宽屏在自动与关闭之间切换，窄屏在始终与关闭之间切换）。
    ToggleSplitKeyboard,

    /// 启动语音输入。
    Voice,

    /// 打开剪贴板面板。
    Clipboard,

    /// 打开快捷翻译。
    Translate,

    /// 进入键盘高度调节模式。
    Resize,

    /// 打开常用语面板。
    Phrases,

    /// 切换系统输入法。
    SwitchInputMethod,

    /// 打开宿主设置页。
    Settings,

    /// 右端固定入口：收起软键盘。
    HideKeyboard,
}
