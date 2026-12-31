//! 当前盖在键盘区域上的全自绘面板状态。

use crate::panel::ToolbarTool;
use crate::panel::state::catalog_kind::CatalogKind;
use crate::panel::state::edit_tile::EditTile;
use crate::panel::voice::{VOICE_WAVE_BARS, VoiceTarget};

/// 当前盖在键盘区域上的全自绘面板状态。
#[derive(Debug, Clone, PartialEq)]
pub enum ActivePanel {
    /// 正常软键盘，无覆盖面板。
    None,

    /// 候选词展开网格（支持单字筛选与上下滑动）。
    CandidateGrid {
        /// 垂直滚动偏移（像素，>= 0）。
        scroll_y: f32,

        /// 最大可滚动偏移（像素）。
        max_scroll_y: f32,
    },

    /// 键盘布局切换面板（全键盘 / 九宫格 / 十四键 / 双拼 / 五笔 / 注音）。
    LayoutPicker,

    /// 符号或 Emoji 分类面板。
    Catalog {
        /// 当前分组（符号 / 表情）。
        kind: CatalogKind,

        /// 当前选中的左侧分类下标（`0` 为「常用」，`1..` 对应 Core 目录分类）。
        category_idx: usize,

        /// 主网格垂直滚动偏移（像素，>= 0）。
        scroll_y: f32,

        /// 主网格最大可滚动偏移（像素）。
        max_scroll_y: f32,

        /// 符号面板锁定开关（未锁定时上屏一个符号自动返回键盘）。
        locked: bool,

        /// 底部/左侧分类页签栏的滚动偏移（像素，>= 0）。
        tab_scroll: f32,

        /// 网格横向滑动切分类时的实时水平偏移（像素）。
        swipe_dx: f32,

        /// 按住格子时的放大预览气泡 `(item, [x, y, w, h])`。
        pressed_cell: Option<(String, [f32; 4])>,
    },

    /// 文字编辑板（方向键、开始/取消选择、全选、复制、剪切、粘贴）。
    Edit {
        /// 是否处于选择态（方向键携带选区扩展）。
        selecting: bool,

        /// 当前手指按住的按键（绘制按压高亮反馈）。
        pressed: Option<EditTile>,
    },

    /// 功能面板（页签 0「常用功能」5 列宫格，页签 1「键盘设置」就地开关）。
    Functions {
        /// 当前页签：`0` = 常用功能，`1` = 键盘设置。
        tab: usize,
    },

    /// 定制工具栏面板（已放工具顺序 + 全部工具勾选 + 恢复默认）。
    Toolbar {
        /// 正在编辑中的工具栏排列，点「完成」才提交保存。
        placed: Vec<ToolbarTool>,

        /// 垂直滚动偏移（像素，>= 0）。
        scroll_y: f32,

        /// 最大可滚动偏移（像素）。
        max_scroll_y: f32,
    },

    /// 剪贴板与常用语面板（页签 0 剪贴板支持左滑删除/展开拆词，页签 1 常用语支持分组/置顶/删除）。
    Clipboard {
        /// 当前页签：`0` = 剪贴板，`1` = 常用语。
        tab: usize,

        /// 常用语当前分组下标。
        group_idx: usize,

        /// 常用语底部分组栏水平滚动偏移（像素，>= 0）。
        group_scroll_px: f32,

        /// 当前展开操作条的卡片下标。
        expanded: Option<usize>,

        /// 剪贴板右上角清空二次确认态。
        clear_armed: bool,

        /// 列表垂直滚动偏移（像素，>= 0）。
        scroll_y: f32,

        /// 列表最大滚动偏移（像素）。
        max_scroll_y: f32,

        /// 正在左滑删除的剪贴板卡片下标与水平位移（负数）。
        swipe_index: Option<usize>,
        swipe_offset_px: f32,
    },

    /// 拆词滑动连选面板（把一段文字流式切块，支持点选与横滑连选，底栏全选/复制/完成）。
    Pieces {
        /// 切分后的小块。
        pieces: Vec<String>,

        /// 每块是否选中。
        selected: Vec<bool>,

        /// 垂直滚动偏移（像素，>= 0）。
        scroll_y: f32,

        /// 最大滚动偏移（像素）。
        max_scroll_y: f32,
    },

    /// 全自绘语音输入面板（波形 + 左右撤回/发送弧区 + 话筒/收起/回键盘）。
    Voice {
        /// 是否由长按空格触发（松手按 `target` 决定撤回或发送）。
        holding: bool,

        /// 麦克风还没开始收音，收到第一帧音量后转为 `false`。
        preparing: bool,

        /// 说完了，正在等最终识别结果。
        recognizing: bool,

        /// 手指当前命中的拖选区。
        target: VoiceTarget,

        /// 右侧动作区文案（如「发送」「搜索」「完成」）。
        action_label: String,

        /// 最近 24 帧音量水平（0.0..=1.0），从右往左流动。
        levels: [f32; VOICE_WAVE_BARS],
    },
}

impl ActivePanel {
    /// 是否正在展示任意覆盖面板。
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::None)
    }

    /// 构造默认候选展开网格态。
    pub fn candidate_grid() -> Self {
        Self::CandidateGrid {
            scroll_y: 0.0,
            max_scroll_y: 0.0,
        }
    }

    /// 构造默认符号 / 表情目录面板态（缺省落在「常用」分类）。
    pub fn catalog(kind: CatalogKind) -> Self {
        Self::Catalog {
            kind,
            category_idx: 0,
            scroll_y: 0.0,
            max_scroll_y: 0.0,
            locked: false,
            tab_scroll: 0.0,
            swipe_dx: 0.0,
            pressed_cell: None,
        }
    }

    /// 构造默认文字编辑板态。
    pub fn edit() -> Self {
        Self::Edit {
            selecting: false,
            pressed: None,
        }
    }

    /// 构造功能面板态（默认落在指定页签）。
    pub fn functions(tab: usize) -> Self {
        Self::Functions { tab: tab.min(1) }
    }

    /// 构造定制工具栏面板态（带入当前已保存的工具顺序）。
    pub fn toolbar(placed: Vec<ToolbarTool>) -> Self {
        Self::Toolbar {
            placed,
            scroll_y: 0.0,
            max_scroll_y: 0.0,
        }
    }

    /// 构造剪贴板或常用语面板态。
    pub fn clipboard(phrases_first: bool) -> Self {
        Self::Clipboard {
            tab: usize::from(phrases_first),
            group_idx: 0,
            group_scroll_px: 0.0,
            expanded: None,
            clear_armed: false,
            scroll_y: 0.0,
            max_scroll_y: 0.0,
            swipe_index: None,
            swipe_offset_px: 0.0,
        }
    }

    /// 构造拆词滑动连选面板态。
    pub fn pieces(pieces: Vec<String>) -> Self {
        let len = pieces.len();
        Self::Pieces {
            pieces,
            selected: vec![false; len],
            scroll_y: 0.0,
            max_scroll_y: 0.0,
        }
    }

    /// 构造语音输入面板态。
    pub fn voice(holding: bool, action_label: impl Into<String>) -> Self {
        Self::Voice {
            holding,
            preparing: false,
            recognizing: false,
            target: VoiceTarget::None,
            action_label: action_label.into(),
            levels: [0.0; VOICE_WAVE_BARS],
        }
    }
}
