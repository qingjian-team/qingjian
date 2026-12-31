//! 候选窗口的输出端。

use qingjian_platform::protocol::{Frame, ScreenRect};
use qingjian_platform::{CandidateRenderer, FontSize};
use qingjian_render::{HitTarget, Mode, TextSizes, TextWeights, UserFonts};

use crate::dispatch::{KeyHintView, PanelFrame};

/// 候选、拼音、译文、序号四处字号（0 为跟随主题）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FontSizes {
    pub candidate: FontSize,
    pub preedit: FontSize,
    pub annotation: FontSize,
    pub index: FontSize,
}

impl FontSizes {
    /// 换成渲染器的写法，跟随主题的为 `None`。
    pub(crate) fn text_sizes(self) -> TextSizes {
        TextSizes {
            candidate: self.candidate.get(),
            preedit: self.preedit.get(),
            annotation: self.annotation.get(),
            index: self.index.get(),
        }
    }
}

/// 候选窗口 / 状态条的画法。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderSettings {
    /// 由谁画（`[general] renderer`）。
    pub renderer: CandidateRenderer,

    /// 当前主题选的几处字体（[`qingjian_platform::FontSlot`]）。
    pub fonts: UserFonts,

    /// 主题 id（`[general] theme`，已按旧写法兼容解析）。
    pub theme: String,

    /// 候选、拼音、译文、序号字号，盖过主题。
    pub font_sizes: FontSizes,

    /// 候选、拼音、译文、序号的字重（100–900），盖过主题。
    pub weights: TextWeights,

    /// 过渡动画（`[general] animations`）。
    pub animations: bool,

    /// 竖排窗口在光标上方时倒着排（`[general] vertical_reverse_above`）。
    pub reverse_above: bool,

    /// 开启译文显示时横排固定预留译文行高度，避免有无译文切换时窗口高度来回跳动。
    pub keep_annotation_line: bool,

    /// 用户主题目录的戳（`ThemeLibrary::stamp`）：主题文件改了它就变，UI 线程据此重读主题。
    pub themes_stamp: u64,
}

/// Router 只产出帧，画交给它；Windows 上由 UI 线程实现。
pub trait CandidateSink: Send {
    /// 把候选窗口摆到 `rect`（组句范围的屏幕矩形）下方并按 `frame` 重绘；`mode` 给主题显示中 / 英等状态。
    /// `key_hint` 是候选窗旁要不要贴键位提示，`None` 收起。
    fn show(&self, frame: Frame, mode: Mode, rect: ScreenRect, key_hint: Option<KeyHintView>);

    fn hide(&self);

    /// 画符号面板：贴在 `rect` 下方；没有矩形（从菜单打开、没在组句）时摆在鼠标旁，已显示着就留在原处。
    fn show_panel(&self, frame: PanelFrame, rect: Option<ScreenRect>);

    fn hide_panel(&self);

    /// 换画法：装上时与配置热加载后调，只在设置变了时调。
    fn configure(&self, settings: RenderSettings);

    /// 在候选窗口上弹右键菜单，点中的项经工人通道回给 Router。
    fn show_menu(&self, _menu: CandidateMenu) {}

    /// 弹出系统原生译文编辑框，确认后的文本经 [`CandidateMouse::TranslationEdited`] 回来。
    fn edit_translation(&self, _offset: usize, _current: String) {}

    /// 收起还弹着的右键菜单，返回它原来是不是弹着。窗口可以稍后才收，但再调一次必须返回 `false`。
    fn close_menu(&self) -> bool {
        false
    }

    /// 候选窗口当前是不是在光标上方倒着排（1 号在最底，9 号在最顶）。
    fn reversed(&self) -> bool {
        false
    }
}

/// 候选窗口上的鼠标操作（UI 线程经工人通道送给 Router）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CandidateMouse {
    /// 左键点中候选或译词。
    Click(HitTarget),

    /// 右键这一页第 `offset` 格，光标在屏幕 `point`（物理像素）。
    Menu { offset: usize, point: (i32, i32) },

    /// 右键菜单里点中了编号 `id` 的项。
    MenuPick { offset: usize, id: u32 },

    /// 原生编辑框确认了新的候选文本。
    TranslationEdited { offset: usize, text: String },
    /// 滚轮翻页：正数往后翻（点翻页箭头走 `Click(HitTarget::Page)`）。
    Page(isize),
}

/// 右键候选弹的菜单。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CandidateMenu {
    /// 这一页第几格（从 0 起），点中的项连同它回给 Router。
    pub offset: usize,

    /// 弹在屏幕哪一点（物理像素）。
    pub point: (i32, i32),

    /// 各项的编号与标题（[`qingjian_platform::candidate_menu::CandidateAction`]）。
    pub items: Vec<(u32, &'static str)>,
}

/// 不画候选窗口的空实现。
pub struct NoopSink;

impl CandidateSink for NoopSink {
    fn show(&self, _frame: Frame, _mode: Mode, _rect: ScreenRect, _key_hint: Option<KeyHintView>) {}

    fn hide(&self) {}

    fn show_panel(&self, _frame: PanelFrame, _rect: Option<ScreenRect>) {}

    fn hide_panel(&self) {}

    fn configure(&self, _settings: RenderSettings) {}
}
