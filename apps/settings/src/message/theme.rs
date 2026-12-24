//! 「获取更多主题」页与主题卡片右键菜单的消息。

use qingjian_platform::LayoutMode;

use crate::i18n::tr;

#[derive(Debug, Clone)]
pub enum ThemeMessage {
    /// 取主题清单（失败后的「重试」也是它）。
    Fetch,

    /// 下载或更新清单里的这一个（id）。
    Download(String),

    Use(String),

    /// 换回下载前用的那个。
    Undo,

    /// 按风格筛选，`None` 是全部。
    Tag(Option<String>),

    /// 打开详情窗（id）。
    Open(String),

    CloseDetail,

    /// 详情窗里看哪个显示面、看不看深色。
    Surface(Surface),

    Dark(bool),

    /// 移除一个用户主题：能重新下载的直接移除，自己导入的先确认。
    RequestRemove(String),

    ConfirmRemove,

    CancelRemove,

    /// 系统绘制时不生效，换成青简渲染器。
    UseRenderer,
}

/// 详情窗里能看的显示面，与清单里的截图一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Horizontal,

    Vertical,

    Panel,

    Keyboard,

    Status,
}

impl Surface {
    pub const ALL: [Self; 5] = [
        Self::Horizontal,
        Self::Vertical,
        Self::Panel,
        Self::Keyboard,
        Self::Status,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => LayoutMode::Horizontal.label(),
            Self::Vertical => LayoutMode::Vertical.label(),
            Self::Panel => tr("more_themes.panel"),
            Self::Keyboard => tr("more_themes.keyboard"),
            Self::Status => tr("more_themes.status"),
        }
    }

    /// 截图文件名。
    pub fn file(self, dark: bool) -> String {
        let name = match self {
            Self::Horizontal => "horizontal",
            Self::Vertical => "vertical",
            Self::Panel => "panel",
            Self::Keyboard => "keyboard",
            Self::Status => "status",
        };
        if dark {
            format!("{name}-dark.webp")
        } else {
            format!("{name}.webp")
        }
    }
}
