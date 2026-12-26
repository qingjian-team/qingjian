//! 一帧要画的全部内容：顶部拼音行、候选行、高亮、页脚、右侧整句补全，以及给主题显示的输入状态。只是展示形态，不含排序或查词。

mod mode;
mod preedit;
mod row;
mod tone;

pub use mode::Mode;
pub use preedit::{Preedit, PreeditSegment, PreeditStyle};
pub use row::Row;
pub use tone::Tone;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frame {
    /// 顶部拼音行；配置成只在行内显示时为 `None`。
    pub preedit: Option<Preedit>,

    /// 候选行。
    pub rows: Vec<Row>,

    /// 高亮行；`None` 不高亮。
    pub highlighted: Option<usize>,

    /// 横排展开成矩阵时每行几格，`rows` 按行优先排开、空位是空行；0 为没展开。
    pub columns: usize,

    /// 矩阵各列要留几个候选字宽（壳按整份候选估的，滚动、移动高亮时不变，窗口才不跳）；空着就按视口里的内容实测。
    pub column_ems: Vec<f32>,

    /// 右下角页码。
    pub footer: Option<String>,

    /// 往前还有页（矩阵展开时是往上还有屏）：主题拿来把翻不动的箭头画淡。
    pub previous_page: bool,

    /// 往后还有页。
    pub next_page: bool,

    /// 拼音行右侧的整句补全（云联想），组句时才有。
    pub sentence: Option<String>,

    /// 拼音行右侧的一句临时状态（删了什么词），有它时不画整句补全。
    pub status: Option<String>,

    /// 输入状态（中 / 英、简 / 繁、标点、方案）。
    pub mode: Mode,

    /// 候选倒着排：第一个在最后（竖排就是最下面）。窗口在光标上方时壳打开它，序号从靠近输入行的一头数；
    /// 序号、高亮、点击仍按原来的下标。
    pub reversed: bool,

    /// 开启译文显示时横排固定预留译文行高度，避免有译文与无译文的候选切换时窗口高度来回跳动。
    pub keep_annotation_line: bool,

    /// `vcol` 查询的预览色（sRGB 分量与不透明度，各 0–255），由引擎按查询类型给出；
    /// 别的查询为 `None`。渲染器把它画在候选窗内容区右上角。
    pub swatch: Option<[u8; 4]>,
}

impl Frame {
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.preedit.is_none() && self.trailing().is_none()
    }

    /// 顶部要不要画一行（拼音或右侧文字任一存在）。
    pub fn has_top_line(&self) -> bool {
        self.preedit.is_some() || self.trailing().is_some()
    }

    /// 拼音行右侧画什么：状态优先，其次整句补全；`bool` 是要不要带云朵。
    pub fn trailing(&self) -> Option<(&str, bool)> {
        self.status
            .as_deref()
            .map(|s| (s, false))
            .or_else(|| self.sentence.as_deref().map(|s| (s, true)))
    }
}
