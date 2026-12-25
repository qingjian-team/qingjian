//! 面板点按命中的结果。

use crate::layout::KeyboardMode;
use crate::panel::{FunctionFeature, ToolbarTool};
use crate::session::EditAction;

/// 面板点击命中结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanelHit {
    /// 关闭面板回到软键盘。
    Close,

    /// 候选网格显式切换「全部 / 单字」筛选（`false` = 全部，`true` = 单字）。
    SetSingleChars(bool),

    /// 候选网格选中第 `index` 个候选。
    SelectCandidate(usize),

    /// 候选网格换到上一批候选。
    PreviousCandidateBatch,

    /// 候选网格换到下一批候选。
    NextCandidateBatch,

    /// 面板内退格删除。
    Backspace,

    /// 面板内重输清空组句。
    Clear,

    /// 布局选择器选定某个中文主键盘模式。
    PickMode(KeyboardMode),

    /// 布局选择器切到英文 26 键。
    PickEnglish,

    /// 布局选择器切到日语罗马音。
    PickJapanese,

    /// 目录面板选中第 `idx` 个分类。
    SelectCategory(usize),

    /// 符号面板切换锁定开关（不锁定时上屏一个符号自动返回键盘）。
    ToggleCatalogLock,

    /// 目录面板点选一个符号或 Emoji 条目。
    CommitItem(String),

    /// 编辑板切换「开始选择 / 取消选择」。
    ToggleSelecting,

    /// 编辑板执行文本编辑动作（方向移动、全选、复制、剪切、粘贴）。
    EditAction(EditAction),

    /// 功能面板切换页签（0 = 常用功能，1 = 键盘设置）。
    SwitchFunctionTab(usize),

    /// 功能面板执行宫格功能项。
    RunFunction(FunctionFeature),

    /// 功能面板切换就地键盘设置开关。
    ToggleQuickSetting(&'static str),

    /// 点右上角设置图标打开宿主完整设置页。
    OpenSettings,

    /// 定制工具栏：点全部工具区的某一项（已放则移除，未放则加到末尾）。
    ToolbarToggle(ToolbarTool),

    /// 定制工具栏：点已放工具区第 `index` 项将其移除。
    ToolbarRemove(usize),

    /// 定制工具栏：恢复默认工具排列。
    ToolbarReset,

    /// 定制工具栏：保存并关闭面板。
    ToolbarSave,

    /// 剪贴板面板切换页签（0 = 剪贴板，1 = 常用语）。
    ClipboardSwitchTab(usize),

    /// 剪贴板右上角清空按钮（二次确认）。
    ClipboardClearTap,

    /// 常用语页签右上角 `+` 新增常用语。
    PhraseAdd,

    /// 剪贴板/常用语展开或收起某张卡片的操作条。
    ClipboardToggleExpand(usize),

    /// 剪贴板：编辑第 `index` 条文字。
    ClipEdit(usize),

    /// 剪贴板：把第 `index` 条存为常用语。
    ClipSavePhrase(usize),

    /// 剪贴板：对第 `index` 条进入拆词面板。
    ClipOpenPieces(usize),

    /// 剪贴板：发送图片条目到输入框。
    ClipCommitImage(String),

    /// 剪贴板：保存图片条目到系统相册。
    ClipSaveImage(String),

    /// 剪贴板：删除第 `index` 条。
    ClipDelete(usize),

    /// 常用语：切换底部分组。
    PhraseSelectGroup(usize),

    /// 常用语：编辑 `global_index`。
    PhraseEdit(usize),

    /// 常用语：把 `global_index` 移到首位。
    PhraseMoveTop(usize),

    /// 常用语：删除 `global_index`。
    PhraseDelete(usize),

    /// 拆词面板：返回剪贴板面板。
    PiecesBack,

    /// 拆词面板：点击切换单个芯片选中态。
    PiecesToggleChip(usize),

    /// 拆词面板：全选 / 取消全选。
    PiecesToggleAll,

    /// 拆词面板：复制已选文字到系统剪贴板。
    PiecesCopy,

    /// 拆词面板：提交已选文字并关闭面板。
    PiecesDone,

    /// 语音面板：撤回取消本次录音。
    VoiceCancel,

    /// 语音面板：结束录音（`act` 执行回车动作，`hide` 收起键盘）。
    VoiceFinish { act: bool, hide: bool },
}
