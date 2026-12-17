//! 九宫格 / 数字键盘左侧栏的单个条目槽位（拼音音节或常用标点）。

#[derive(Debug, Clone)]
pub struct SideSlot {
    /// 条目在当前侧栏列表里的下标。
    pub index: usize,

    /// 显示文字（拼音音节或标点符号）。
    pub label: String,

    /// `true` 表示九宫格拼音音节筛选，`false` 表示直接上屏的标点/符号。
    pub is_pinyin: bool,

    /// 左上角 x（像素）。
    pub x: f32,

    /// 左上角 y（像素）。
    pub y: f32,

    /// 宽度（像素）。
    pub width: f32,

    /// 高度（像素）。
    pub height: f32,
}

impl SideSlot {
    /// 像素点 `(px, py)` 是否落在该条目内。
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.width && py >= self.y && py <= self.y + self.height
    }
}
