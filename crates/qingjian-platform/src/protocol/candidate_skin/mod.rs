//! 主题派生的候选窗回退外观：给系统界面宿主里由 TSF DLL 自绘的 GDI 候选窗用。
//!
//! 只带能由 GDI 画出来的东西（颜色、圆角、字族）；主题的背景图、阴影、动画仍只在青简渲染器里生效。
//! 配色拆成浅色、深色两套，DLL 按当前系统外观选。

use serde::{Deserialize, Serialize};

mod palette;

pub use palette::CandidatePalette;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateSkin {
    /// 浅色外观。
    pub light: CandidatePalette,

    /// 深色外观。
    pub dark: CandidatePalette,

    /// 窗口圆角（逻辑像素，96 DPI）。0 为方角。
    #[serde(default)]
    pub corner_radius: u16,

    /// 候选字体族；`None` 用 DLL 内置的 `Microsoft YaHei UI`。
    #[serde(default)]
    pub font_family: Option<String>,

    /// 译文可用的字体族，按顺序用第一个字都全的；都不行时与候选一样。旧 Server 不带这个字段。
    #[serde(default)]
    pub annotation_font_families: Vec<String>,

    /// 拼音行字体族；`None` 与候选一样。旧 Server 不带这个字段。
    #[serde(default)]
    pub preedit_font_family: Option<String>,

    /// 序号与页码字体族；`None` 与候选一样。旧 Server 不带这个字段。
    #[serde(default)]
    pub index_font_family: Option<String>,
}
