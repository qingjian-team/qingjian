//! 出图的设置，从命令行收齐。

use std::path::Path;

use qingjian_render::Layout;

/// 出图的设置。
pub struct Options<'a> {
    /// PNG 与 `frames.json` 的输出目录。
    pub out: &'a Path,

    /// 竖排或横排。
    pub layout: Layout,

    /// 深色主题。
    pub dark: bool,

    /// 内置主题 id 或用户主题目录；不给用缺省的浅 / 深色。
    pub theme: Option<&'a str>,

    /// 点 → 像素倍数。
    pub scale: f32,

    /// 一页几个候选。
    pub page_size: usize,

    /// 不画译词（学习语言选「不显示」时的样子）。
    pub no_translation: bool,

    /// 光标前的文字，每次查询前交给引擎。
    pub context: Option<&'a str>,
}
