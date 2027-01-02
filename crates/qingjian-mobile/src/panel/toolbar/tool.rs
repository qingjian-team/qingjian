//! 工具栏中间可放的定制工具项。

use crate::panel::toolbar::action::ToolbarAction;
use crate::surface::icons::PanelIcon;

/// 工具栏中间可放的定制工具项。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ToolbarTool {
    Emoji,
    Keyboards,
    Voice,
    Symbols,
    Clipboard,
    Translate,
    Resize,
    Phrases,
    SwitchInputMethod,
    Settings,
    Edit,

    /// 分离键盘快捷开关。
    SplitKeyboard,
}

impl ToolbarTool {
    /// 全部可选工具（按 Android `ToolbarTool.entries` 固定顺序；iOS 暂隐藏未接入的分离键盘）。
    pub const ALL: &[Self] = &[
        Self::Emoji,
        Self::Keyboards,
        Self::Voice,
        Self::Symbols,
        Self::Clipboard,
        Self::Translate,
        Self::Resize,
        Self::Phrases,
        Self::SwitchInputMethod,
        Self::Settings,
        Self::Edit,
        #[cfg(not(target_os = "ios"))]
        Self::SplitKeyboard,
    ];

    /// 缺省工具栏配置，也是「恢复默认」回到的顺序（与安卓 `ToolbarTool.DEFAULT` 同值）。
    pub const DEFAULT: [Self; 8] = [
        Self::Emoji,
        Self::Keyboards,
        Self::Voice,
        Self::Symbols,
        Self::Clipboard,
        Self::Translate,
        Self::Resize,
        Self::Edit,
    ];

    /// 持久化键名（与 Android `ToolbarTool.name` 一致）。
    pub const fn key(self) -> &'static str {
        match self {
            Self::Emoji => "EMOJI",
            Self::Keyboards => "KEYBOARDS",
            Self::Voice => "VOICE",
            Self::Symbols => "SYMBOLS",
            Self::Clipboard => "CLIPBOARD",
            Self::Translate => "TRANSLATE",
            Self::Resize => "RESIZE",
            Self::Phrases => "PHRASES",
            Self::SwitchInputMethod => "SWITCH_INPUT_METHOD",
            Self::Settings => "SETTINGS",
            Self::Edit => "EDIT",
            Self::SplitKeyboard => "SPLIT_KEYBOARD",
        }
    }

    /// 紧凑展示文案（工具栏胶囊内显示）。
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Emoji => "表情",
            Self::Keyboards => "键盘",
            Self::Voice => "语音",
            Self::Symbols => "符号",
            Self::Clipboard => "剪贴",
            Self::Translate => "翻译",
            Self::Resize => "高度",
            Self::Phrases => "常用",
            Self::SwitchInputMethod => "切法",
            Self::Settings => "设置",
            Self::Edit => "编辑",
            Self::SplitKeyboard => "分离",
        }
    }

    /// 对应的 24×24 矢量图标。
    pub const fn icon(self) -> PanelIcon {
        match self {
            Self::Emoji => PanelIcon::Emoji,
            Self::Keyboards => PanelIcon::Keyboard,
            Self::Voice => PanelIcon::Mic,
            Self::Symbols => PanelIcon::Symbols,
            Self::Clipboard => PanelIcon::Clipboard,
            Self::Translate => PanelIcon::Translate,
            Self::Resize => PanelIcon::Resize,
            Self::Phrases => PanelIcon::Phrases,
            Self::SwitchInputMethod => PanelIcon::Globe,
            Self::Settings => PanelIcon::Settings,
            Self::Edit => PanelIcon::Cursor,
            Self::SplitKeyboard => PanelIcon::SplitKeyboard,
        }
    }

    /// 完整名称（定制工具栏面板宫格内显示）。
    pub const fn label(self) -> &'static str {
        match self {
            Self::Emoji => "表情",
            Self::Keyboards => "切换键盘",
            Self::Voice => "语音",
            Self::Symbols => "符号",
            Self::Clipboard => "剪贴板",
            Self::Translate => "翻译",
            Self::Resize => "键盘高度",
            Self::Phrases => "常用语",
            Self::SwitchInputMethod => "切换输入法",
            Self::Settings => "设置",
            Self::Edit => "编辑",
            Self::SplitKeyboard => "分离键盘",
        }
    }

    /// 按持久化名字解析单个工具。
    pub fn from_key(name: &str) -> Option<Self> {
        match name.trim() {
            "EMOJI" => Some(Self::Emoji),
            "KEYBOARDS" => Some(Self::Keyboards),
            "VOICE" => Some(Self::Voice),
            "SYMBOLS" => Some(Self::Symbols),
            "CLIPBOARD" => Some(Self::Clipboard),
            "TRANSLATE" => Some(Self::Translate),
            "RESIZE" => Some(Self::Resize),
            "PHRASES" => Some(Self::Phrases),
            "SWITCH_INPUT_METHOD" => Some(Self::SwitchInputMethod),
            "SETTINGS" => Some(Self::Settings),
            "EDIT" => Some(Self::Edit),
            #[cfg(not(target_os = "ios"))]
            "SPLIT_KEYBOARD" => Some(Self::SplitKeyboard),
            _ => None,
        }
    }

    /// 解析逗号分隔的持久化串；`None` 返回默认配置，空串返回空列表，去重且忽略未知项。
    pub fn parse_csv(value: Option<&str>) -> Vec<Self> {
        let Some(raw) = value else {
            return Self::DEFAULT.to_vec();
        };
        let mut out = Vec::new();
        for part in raw.split(',') {
            if let Some(tool) = Self::from_key(part)
                && !out.contains(&tool)
            {
                out.push(tool);
            }
        }
        out
    }

    /// 格式化成逗号分隔的持久化串。
    pub fn format_csv(tools: &[Self]) -> String {
        tools.iter().map(|t| t.key()).collect::<Vec<_>>().join(",")
    }

    /// 转成工具栏语义动作。
    pub const fn to_action(self) -> ToolbarAction {
        match self {
            Self::Emoji => ToolbarAction::Emoji,
            Self::Keyboards => ToolbarAction::LayoutPicker,
            Self::Voice => ToolbarAction::Voice,
            Self::Symbols => ToolbarAction::Symbols,
            Self::Clipboard => ToolbarAction::Clipboard,
            Self::Translate => ToolbarAction::Translate,
            Self::Resize => ToolbarAction::Resize,
            Self::Phrases => ToolbarAction::Phrases,
            Self::SwitchInputMethod => ToolbarAction::SwitchInputMethod,
            Self::Settings => ToolbarAction::Settings,
            Self::Edit => ToolbarAction::Edit,
            Self::SplitKeyboard => ToolbarAction::ToggleSplitKeyboard,
        }
    }
}
