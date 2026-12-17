//! 候选条中单个候选词的像素槽位（用于绘制与点击命中）。

use std::ops::Range;

use crate::layout::candidate::gloss_tone::GlossTone;

/// 候选条里一个候选词的内容与像素位置。
#[derive(Debug, Clone)]
pub struct CandidateSlot {
    /// 对应当前候选列表的下标。
    pub index: usize,

    /// 候选词文本。
    pub word: String,

    /// 可选辅学释义纯文本（用于快照与无障碍）。
    pub gloss: String,

    /// 经振假名拆分与最大宽度截断后的释义分段。
    pub gloss_segments: Vec<(String, GlossTone)>,

    /// 释义整行绘制宽度（像素）。
    pub gloss_width_px: f32,

    /// 是否生词（使用生词高亮色）。
    pub fresh: bool,

    /// 是否云联想词（使用云端高亮色）。
    pub cloud: bool,

    /// 是否通讯录联系人名字。
    pub contact: bool,

    /// 与首选不同的字节范围（供差异字高亮）。
    pub diff: Vec<Range<usize>>,

    /// 左上角 x（像素，已减去水平滚动偏移）。
    pub x: f32,

    /// 左上角 y（像素）。
    pub y: f32,

    /// 宽度（像素）。
    pub width: f32,

    /// 高度（像素）。
    pub height: f32,
}

impl CandidateSlot {
    /// 像素点 `(px, py)` 是否落在该候选槽内。
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }
}
