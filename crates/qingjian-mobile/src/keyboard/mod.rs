//! 移动端全自绘输入法门面 [`MobileKeyboard`]：把输入会话、布局、多点手势与脏矩形渲染器装配成一个稳定实例。

mod accessibility;
pub(crate) mod action;
mod choice;
mod clipboard;
pub(crate) mod delete;
mod fling;
mod frame;
mod language;
mod overlay;
mod overlays;
mod session;
mod settings;
mod side;
mod strip;
mod top_bar;
mod touch;
mod voice;

use std::path::Path;

use qingjian_core::Engine;

use crate::error::MobileError;
use crate::gesture::{ActiveChoicePopup, GestureTracker};
use crate::keyboard::delete::step::DeletedStep;
use crate::keyboard::fling::active::ActiveFling;
use crate::keyboard::overlay::drag::state::PanelDrag;
use crate::keyboard::overlay::repeat::PanelRepeat;
use crate::keyboard::side::drag::SideDrag;
use crate::keyboard::strip::toolbar_drag::ToolbarDrag;
use crate::layout::{CandidateSlot, KeyboardLayout, KeyboardMode, LayoutSpec, SurfaceMetrics};
use crate::overlays::OverlayState;
use crate::panel::{ActivePanel, ClipboardData, QuickToggles, ToolbarTool};
use crate::session::{InputSession, assemble_mobile_engine};
use crate::surface::KeyboardSurface;
use crate::theme::MobilePalette;
use crate::top_bar::TopBar;

fn update_scroll_velocity(
    last_pos: &mut f32,
    last_ms: &mut u64,
    velocity_px_s: &mut f32,
    next_pos: f32,
    time_ms: u64,
) {
    let dt_ms = time_ms.saturating_sub(*last_ms);
    if dt_ms > 0 {
        let inst_v = -((next_pos - *last_pos) / (dt_ms as f32 / 1000.0));
        *velocity_px_s = if velocity_px_s.abs() < 1.0 {
            inst_v
        } else {
            *velocity_px_s * 0.4 + inst_v * 0.6
        };
        *last_pos = next_pos;
        *last_ms = time_ms;
    }
}

fn min_tick(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

/// 键盘高度 100% 时的键盘区基准逻辑高度（4 排 × 54pt，与安卓 `ROW_HEIGHT_DP` 同值）。
const BASE_KEYBOARD_HEIGHT_PT: f32 = 216.0;

/// 缺省回车键文案（空串表示无自定义动作，绘制矢量回车图标）。
const DEFAULT_RETURN_LABEL: &str = "";

pub struct MobileKeyboard {
    /// 输入引擎与组句会话。
    session: InputSession,

    /// 多点触控与长按/滚动状态机。
    gesture: GestureTracker,

    /// 分层底图缓存 + 脏矩形渲染器。
    surface: KeyboardSurface,

    /// 当前主题配色。
    palette: MobilePalette,

    /// 当前主题 id（用于深浅切换时重算）。
    theme_id: String,

    /// 当前容器几何参数。
    metrics: SurfaceMetrics,

    /// 当前键盘模式（全键盘 / 九宫格 / 十四键 / 双拼 / 五笔 / 注音 / 数字）。
    mode: KeyboardMode,

    /// 进入数字子页前的主输入布局（数字页按「返回」时回到它）。
    primary_mode: KeyboardMode,

    /// 布局附加参数（回车文案、双拼方案与键帽提示开关）。
    layout_spec: LayoutSpec,

    /// 宿主输入框设置的基准回车文案（顶栏覆盖回车文案并在收起后按此恢复）。
    base_return_label: String,

    /// 当前打开在键盘顶部的自绘浮条（常用语/剪贴板编辑条或快捷翻译条）。
    top_bar: TopBar,

    /// 共享自绘浮层状态（图片预览、顶部轻提示条、验证码胶囊、同步霓虹灯）。
    overlays: OverlayState,

    /// 缓存的键盘像素布局。
    layout: KeyboardLayout,

    /// 缓存的候选条像素槽位（保证渲染与点击命中一致）。
    candidate_slots: Vec<CandidateSlot>,

    /// 上一次已排版候选是否需要重算槽位。
    candidates_dirty: bool,

    /// 当前覆盖面板状态（候选展开网格 / 布局选择 / 符号与表情面板）。
    panel: ActivePanel,

    /// 当前目录面板缓存条目列表（符号 / Emoji 分类内容）。
    catalog_cache: Vec<String>,

    /// 用户自定义的符号面板「常用」列表（非空时固定顺序，不再随点击重排，#1198）。
    custom_common_symbols: Vec<String>,

    /// 固定符号面板「常用」顺序（为 true 时即使未自定义列表也保持内置固定顺序，#1198）。
    pin_common_symbols: bool,

    /// 剪贴板与常用语面板缓存数据（打开面板或宿主通知变化时按需加载）。
    clipboard_cache: ClipboardData,

    /// 面板内垂直拖拽滚动态。
    panel_drag: Option<PanelDrag>,

    /// 工具栏 / 展开按钮按下追踪（防止按下就触发又重复在抬手触发）。
    strip_button_pointer: Option<u64>,

    /// 候选条按下那一刻锁定的候选 `(pointer_id, index, word)`，防止按下到抬手间候选变动造成误选（issue #1330）。
    strip_press_candidate: Option<(u64, usize, String)>,

    /// 拼音行拖动移光标状态 `(pointer_id, last_caret)`。
    preedit_drag: Option<(u64, Option<usize>)>,

    /// 当前弹出的长按选择气泡（九宫格数字字母、字母变体、中英键竖排语言、候选译词/删除）。
    choice_popup: Option<ActiveChoicePopup>,

    /// 用户定制的工具栏中间工具列表。
    toolbar_tools: Vec<ToolbarTool>,

    /// 工具栏中间区的水平滚动偏移（像素）。
    toolbar_scroll_px: f32,

    /// 工具栏水平拖拽追踪态。
    toolbar_drag: Option<ToolbarDrag>,

    /// 功能面板「键盘设置」页签就地开关快照。
    quick_toggles: QuickToggles,

    /// 是否处于键盘高度调节模式（候选条变为拖动手柄）。
    resizing: bool,

    /// 拖动高度开始时的基准百分比。
    resize_start_percent: Option<u16>,

    /// 九宫格 / 数字键盘左侧栏垂直滚动偏移（像素）。
    side_scroll_px: f32,

    /// 左侧栏垂直拖拽追踪态。
    side_drag: Option<SideDrag>,

    /// 输入框当前是否有选中文字（默认 true 以兼容不汇报选区的平台，Android 实时同步）。
    has_selection: bool,

    /// 工具栏中间区是否被宿主自动填充 / 验证码浮条占据。
    tools_replaced: bool,

    /// 剪贴板最多保留条数（默认 100）。
    clipboard_limit: usize,

    /// 剪贴板像代码的文字是否启用语法高亮（默认开）。
    code_highlight: bool,

    /// 常用语编辑框「输入码」聚焦态：临时切到直通英文全键盘，离开后恢复主布局。
    code_input_override: bool,

    /// 底层输入框本身要求的直通态（退出浮层编辑框时据此恢复，不误关密码/邮箱直通）。
    base_direct_input: bool,

    /// 长按空格请求启动语音时挂起的指针 id（宿主返回语音不可用时回退为空格移光标）。
    voice_hold_pointer: Option<u64>,

    /// Emoji 面板长按待触发肤色气泡 `(pointer_id, emoji, down_x, down_y, down_ms)`。
    emoji_long_press: Option<(u64, String, f32, f32, u64)>,

    /// 候选展开网格长按待触发候选菜单 `(pointer_id, candidate_index, down_x, down_y, down_ms)`（issue #1018）。
    grid_candidate_long_press: Option<(u64, usize, f32, f32, u64)>,

    /// 面板内可连发按键（编辑板方向键/删键、目录面板删键）的长按连发状态。
    panel_repeat: Option<PanelRepeat>,

    /// 剪贴板图片卡片长按待触发全屏预览 `(pointer_id, path, down_x, down_y, down_ms)`。
    clip_image_long_press: Option<(u64, String, f32, f32, u64)>,

    /// 已触发图片长按预览的手指 id（抬手时吞掉，避免误触发发送图片）。
    clip_preview_pointer: Option<u64>,

    /// 拆词面板长按触发连选 `(pointer_id, chip_idx, down_x, down_y, down_ms)`。
    pieces_long_press: Option<(u64, usize, f32, f32, u64)>,

    /// 拆词面板当前已选芯片拼出的实时预览文字（供 `preedit()` 驱动输入框 `setComposingText`）。
    pieces_preview: String,

    /// 记忆上次停留的符号分类下标、表情分类下标及符号面板锁定态。
    last_symbol_category: usize,
    last_emoji_category: usize,
    catalog_locked: bool,

    /// 记忆常用语上次停留的分组名。
    last_phrase_group: String,

    /// 记忆功能面板上次停留的页签（`0` 常用功能 / `1` 键盘设置）。
    last_function_tab: usize,

    /// 宿主是否用原生越顶浮层（Android `PopupWindow`）渲染长按选择气泡；开启时允许气泡向上越出画布顶边并跳过画布内重画。
    native_choice_popup: bool,

    /// 当前正在进行的惯性滚动动画状态。
    fling: Option<ActiveFling>,

    /// 删除键按下前宿主快照的光标前正文（供上滑清空、下滑删整行与左拖第一格放回）。
    before_backspace: Option<String>,

    /// 本笔删除键左拖已删掉的栈（右滑一格一格放回）。
    drag_deleted: Vec<DeletedStep>,

    /// 本笔删除键左拖开始时的组句基线（非空表示本笔从组句起手，删空拼音后不越界删正文）。
    drag_preedit_before: Option<String>,

    /// 本笔删除键按下那一下从组句里删掉的尾巴（合进第一格记账，右滑放回时完整还原）。
    drag_press_tail: Option<String>,

    /// 本笔删除键左拖开始前的光标前全文基线（松手时按与当前正文的前缀差记「撤销」）。
    drag_before: Option<String>,
}

impl MobileKeyboard {
    /// 从随包只读数据目录与可选用户学习目录启动移动端键盘（mmap 加载 `dict.qj` + `zhangju-lite.qjm`）。
    pub fn open(
        data_dir: &Path,
        user_dir: Option<&Path>,
        metrics: SurfaceMetrics,
        dark: bool,
    ) -> Result<Self, MobileError> {
        let engine = assemble_mobile_engine(data_dir, user_dir)?;
        let session = InputSession::with_dirs(
            engine,
            Some(data_dir.to_path_buf()),
            user_dir.map(Path::to_path_buf),
        );
        Self::from_session(session, metrics, dark)
    }

    /// 用调用方构造的 `Engine` 启动移动端键盘（便于单元测试或自定义装配）。
    pub fn from_engine(
        engine: Engine,
        metrics: SurfaceMetrics,
        dark: bool,
    ) -> Result<Self, MobileError> {
        Self::from_session(InputSession::new(engine), metrics, dark)
    }

    fn from_session(
        session: InputSession,
        mut metrics: SurfaceMetrics,
        dark: bool,
    ) -> Result<Self, MobileError> {
        metrics.chinese_mode = session.chinese_mode();
        let palette = MobilePalette::from_theme_id("qingjian", dark);
        let surface = KeyboardSurface::new()?;
        let mode = KeyboardMode::Qwerty;
        let layout_spec = LayoutSpec {
            return_label: DEFAULT_RETURN_LABEL.to_owned(),
            ..LayoutSpec::default()
        };
        let layout = KeyboardLayout::build(mode, metrics, &layout_spec);
        Ok(Self {
            session,
            gesture: GestureTracker::new(),
            surface,
            palette,
            theme_id: "qingjian".to_owned(),
            metrics,
            mode,
            primary_mode: mode,
            layout_spec,
            base_return_label: DEFAULT_RETURN_LABEL.to_owned(),
            top_bar: TopBar::None,
            overlays: OverlayState::default(),
            layout,
            candidate_slots: Vec::new(),
            candidates_dirty: true,
            panel: ActivePanel::None,
            catalog_cache: Vec::new(),
            custom_common_symbols: Vec::new(),
            pin_common_symbols: false,
            clipboard_cache: ClipboardData::default(),
            panel_drag: None,
            strip_button_pointer: None,
            strip_press_candidate: None,
            preedit_drag: None,
            choice_popup: None,
            toolbar_tools: ToolbarTool::DEFAULT.to_vec(),
            toolbar_scroll_px: 0.0,
            toolbar_drag: None,
            quick_toggles: QuickToggles::default(),
            resizing: false,
            resize_start_percent: None,
            side_scroll_px: 0.0,
            side_drag: None,
            has_selection: true,
            tools_replaced: false,
            clipboard_limit: 100,
            code_highlight: true,
            code_input_override: false,
            base_direct_input: false,
            voice_hold_pointer: None,
            emoji_long_press: None,
            grid_candidate_long_press: None,
            panel_repeat: None,
            clip_image_long_press: None,
            clip_preview_pointer: None,
            pieces_long_press: None,
            pieces_preview: String::new(),
            last_symbol_category: 0,
            last_emoji_category: 0,
            catalog_locked: false,
            last_phrase_group: qingjian_learning::DEFAULT_GROUP.to_owned(),
            last_function_tab: 0,
            native_choice_popup: false,
            fling: None,
            before_backspace: None,
            drag_deleted: Vec::new(),
            drag_preedit_before: None,
            drag_press_tail: None,
            drag_before: None,
        })
    }

    /// 当前画布尺寸 `(width_px, height_px)`。
    pub fn size(&self) -> (u32, u32) {
        (self.layout.width_px, self.layout.height_px)
    }

    /// 当前布局引用（便于测试与无障碍桥接导出节点）。
    pub fn layout(&self) -> &KeyboardLayout {
        &self.layout
    }

    /// 当前输入会话只读引用。
    pub fn session(&self) -> &InputSession {
        &self.session
    }

    #[cfg(test)]
    pub(crate) fn session_mut(&mut self) -> &mut InputSession {
        &mut self.session
    }

    /// 当前应同步到宿主 `setComposingText` / `setMarkedText` 的组合预览串：
    /// - 常用语编辑条打开时恒为空（不碰外部输入框）；
    /// - 快捷翻译条打开时返回当前实时译文；
    /// - 拆词面板打开时返回当前选词预览；
    /// - 其余情况返回会话拼音串。
    pub fn preedit(&self) -> &str {
        match &self.top_bar {
            TopBar::PhraseEditor(_) => "",
            TopBar::Translate(bar) => &bar.live_translation,
            TopBar::None => {
                if matches!(self.panel, ActivePanel::Pieces { .. }) {
                    &self.pieces_preview
                } else {
                    self.session.preedit()
                }
            }
        }
    }

    /// 当前键盘模式。
    pub fn mode(&self) -> KeyboardMode {
        self.mode
    }

    /// 当前覆盖面板只读引用。
    pub fn active_panel(&self) -> &ActivePanel {
        &self.panel
    }

    /// 当前目录面板（符号 / 表情）已加载条目快照。
    pub fn catalog_items(&self) -> &[String] {
        &self.catalog_cache
    }

    /// 当前打开的长按选择气泡只读引用（供测试与无障碍检查）。
    pub fn choice_popup(&self) -> Option<&ActiveChoicePopup> {
        self.choice_popup.as_ref()
    }

    /// 导出当前长按选择气泡的几何与高亮状态 JSON（无气泡时返回 `None`，供 Android 原生越顶 `PopupWindow` 使用）。
    pub fn choice_popup_json(&self) -> Option<String> {
        self.choice_popup.as_ref().map(ActiveChoicePopup::to_json)
    }

    /// 配置是否由宿主原生浮层渲染长按选择气泡（Android 开启后可越过键盘顶边弹出，避免顶排与候选条被画布裁切）。
    pub fn set_native_choice_popup(&mut self, enabled: bool) {
        self.native_choice_popup = enabled;
    }
}
