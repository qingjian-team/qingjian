//! 候选窗口一次绘制的全部内容。窗口记住上一帧，联想结果到了只改一处再重画。

use super::preedit::Preedit;
use super::row::Row;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frame {
    /// 顶部拼音行；配置成只在行内显示时为 `None`。
    pub preedit: Option<Preedit>,

    /// 候选行。
    pub rows: Vec<Row>,

    /// 高亮行下标；不想高亮任何行就给 `usize::MAX`。
    pub highlighted: usize,

    /// 横排展开成矩阵时每行几格，`rows` 按行优先排开、空位是空行；0 为没展开。
    pub columns: usize,

    /// 矩阵各列要留几个候选字宽（按整份候选估的，滚动、移动高亮时不变，窗口才不跳）。
    pub column_ems: Vec<f32>,

    /// 右下角页码。
    pub footer: Option<String>,

    /// 往前 / 往后还有页：主题把翻不动的箭头画淡。
    pub pages_around: (bool, bool),

    /// 拼音行右侧的整句补全（云联想），组句时才有。
    pub sentence: Option<String>,

    /// 拼音行右侧的一句临时状态（删了什么词），有它时不画整句补全。
    pub status: Option<String>,

    /// 输入状态，青简渲染器的主题拿来显示中 / 英、简 / 繁等；系统绘制不用。
    pub mode: qingjian_render::Mode,

    /// 符号面板；有它时这一帧是面板，别的字段不用，一律由青简渲染器画。
    pub panel: Option<qingjian_render::PanelFrame>,

    /// 双拼键位提示；有它时在候选窗旁另开一块窗口画键盘。
    pub keyboard: Option<qingjian_render::Keyboard>,

    /// 竖排窗口在光标上方时候选倒着排（1 紧挨输入行）。
    pub reversed: bool,

    /// 开启译文显示时横排固定预留译文行高度，避免有无译文切换时窗口高度来回跳动。
    pub keep_annotation_line: bool,
}

impl Frame {
    pub fn is_panel(&self) -> bool {
        self.panel.is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
            && self.preedit.is_none()
            && self.trailing().is_none()
            && self.panel.is_none()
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
