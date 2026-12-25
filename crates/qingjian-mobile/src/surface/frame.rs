//! 提交给 [`crate::surface::KeyboardSurface`] 渲染单帧的只读状态快照。

use std::collections::HashSet;

use qingjian_core::SwipePoint;

use crate::gesture::{ActiveChoicePopup, FlickDir, ShiftState};
use crate::layout::{CandidateSlot, KeyboardLayout, KeyboardMode, SideSlot};
use crate::overlays::OverlayState;
use crate::panel::{ActivePanel, ClipboardData, QuickToggles, ToolbarTool};
use crate::session::{CandidateBatch, DisplayCandidate, InputLanguage};
use crate::theme::MobilePalette;
use crate::top_bar::TopBar;

pub struct SurfaceFrame<'a> {
    /// 当前像素布局。
    pub layout: &'a KeyboardLayout,

    /// 当前主题配色。
    pub palette: &'a MobilePalette,

    /// 是否在组句（决定候选条右端是展开还是关闭）。
    pub composing: bool,

    /// 组句拼音串（为空时不显示拼音行，仅展示工具/空闲提示）。
    pub preedit: &'a str,

    /// 拼音行光标所在字符下标（绘制竖线光标）。
    pub preedit_cursor: usize,

    /// 九宫格已定音节在 `preedit` 中的字符范围 `[start, end)`（绘制下划线）。
    pub preedit_pinned: (usize, usize),

    /// 已排好像素位置的候选词槽位。
    pub candidates: &'a [CandidateSlot],

    /// 左侧栏槽位（九宫格拼音筛选或标点；全键盘为空）。
    pub side_slots: &'a [SideSlot],

    /// 左侧栏垂直滚动偏移（像素）。
    pub side_scroll_px: f32,

    /// 当前被按住的键帽 id 集合。
    pub pressed_keys: &'a HashSet<usize>,

    /// 当前弹起气泡 `(key_id, flick_dir)` 列表。
    pub active_popups: &'a [(usize, FlickDir)],

    /// 当前被按住高亮的候选下标。
    pub highlighted_candidate: Option<usize>,

    /// 当前 Shift 状态（决定字母键大小写与 Shift 键高亮）。
    pub shift: ShiftState,

    /// 当前回车键文案（用于底图缓存失效比对）。
    pub return_label: &'a str,

    /// 当前双拼方案键名（用于双拼模式底图缓存失效比对）。
    pub shuangpin_key: &'a str,

    /// 双拼键帽是否显示声韵母提示。
    pub shuangpin_hints: bool,

    /// 当前候选条水平滚动偏移（像素）。
    pub candidate_scroll_px: f32,

    /// 是否处于简体/繁体（用于状态栏提示）。
    pub traditional: bool,

    /// 活跃滑行轨迹点（像素坐标；非滑行态为空）。
    pub swipe_trail: &'a [SwipePoint],

    /// 当前覆盖面板状态（非 `None` 时全画面绘制面板）。
    pub panel: &'a ActivePanel,

    /// 全量展示候选（供候选展开网格按行排版）。
    pub all_candidates: &'a [DisplayCandidate],

    /// 候选网格是否处于单字筛选态。
    pub single_chars: bool,

    /// 候选网格的分批位置；只有一批时为 `None`。
    pub candidate_batch: Option<CandidateBatch>,

    /// 当前激活的主键盘模式（供布局切换面板高亮）。
    pub primary_mode: KeyboardMode,

    /// 当前输入语言（中文 / 英文 / 日语）。
    pub language: InputLanguage,

    /// 点按语言键切到的另一侧配对语言。
    pub partner: InputLanguage,

    /// 当前符号 / 表情分类面板展示的条目列表。
    pub catalog_items: &'a [String],

    /// 当前打开的长按选择气泡（横排字母/数字/译词或竖排语言列表）。
    pub choice_popup: Option<&'a ActiveChoicePopup>,

    /// 用户定制的工具栏中间工具列表。
    pub toolbar_tools: &'a [ToolbarTool],

    /// 工具栏中间可滚动区的水平偏移（像素）。
    pub toolbar_scroll_px: f32,

    /// 功能面板「键盘设置」页签就地开关快照。
    pub quick_toggles: QuickToggles,

    /// 是否处于键盘高度调节模式（候选条变为拖动手柄）。
    pub resizing: bool,

    /// 剪贴板与常用语面板缓存数据。
    pub clipboard_data: &'a ClipboardData,

    /// 输入框当前是否有选中文字（控制编辑板复制/剪切高亮或置灰）。
    pub has_selection: bool,

    /// 工具栏中间区是否被宿主系统自动填充 / 验证码浮条临时替代。
    pub tools_replaced: bool,

    /// 候选字号缩放系数（默认 1.0）。
    pub text_scale: f32,

    /// 键面字号缩放系数（默认 1.0）。
    pub key_text_scale: f32,

    /// 剪贴板最多保留条数（摘要显示「共 N/limit 条」）。
    pub clipboard_limit: usize,

    /// 剪贴板像代码的文字是否按语法上色。
    pub code_highlight: bool,

    /// 顶部自绘浮条（常用语/剪贴板编辑条或快捷翻译条）。
    pub top_bar: &'a TopBar,

    /// 共享自绘浮层（全屏图片预览、顶部轻提示条、验证码胶囊与同步霓虹灯）。
    pub overlays: &'a OverlayState,
}
