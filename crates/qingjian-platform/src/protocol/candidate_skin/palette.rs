//! 系统界面宿主里 TSF 进程内候选窗用的一套配色（不透明 sRGB，`0xRRGGBB`）。
//!
//! 由 Server 从已解析的主题里取出来经 [`super::CandidateSkin`] 下发；DLL 的 GDI 回退窗用它，
//! 所以主题里的背景、文字层级、高亮与高亮上的字色能在开始菜单 / 任务栏搜索框里生效。

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidatePalette {
    /// 窗口底色。
    pub background: u32,

    /// 窗口描边。
    pub border: u32,

    /// 候选词主文字。
    pub text: u32,

    /// 译文、辅码、普通注释与已敲拼音。
    pub gloss: u32,

    /// 提示、剩余拼音等弱文字。
    pub pos: u32,

    /// 序号、页码。
    pub index: u32,

    /// 生词译文。
    pub fresh: u32,

    /// 云端候选与云朵图标。
    pub cloud: u32,

    /// 当前候选项的高亮底色。
    pub highlight: u32,

    /// 高亮行上的候选词。
    pub highlight_text: u32,

    /// 高亮行上的译文、辅码。
    pub highlight_gloss: u32,

    /// 高亮行上的提示、弱文字。
    pub highlight_pos: u32,

    /// 高亮行上的序号、页码。
    pub highlight_index: u32,

    /// 高亮行上的生词译文。
    pub highlight_fresh: u32,

    /// 高亮行上的云端候选与云朵图标。
    pub highlight_cloud: u32,
}
