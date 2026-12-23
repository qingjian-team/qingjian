//! Rust 核心发给原生薄壳执行的系统命令（提交文字、删除、移光标、编辑动作、清空、换行、切换输入法、收起键盘）。

use super::EditAction;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellCommand {
    /// 向当前输入框提交一段文字。
    CommitText(String),

    /// 向当前输入框光标前删除指定字符数。
    DeleteBackward(u32),

    /// 按字符数移动输入框光标（负向左，正向右；空格横滑触发）。
    MoveCursor(i32),

    /// 文本编辑板动作（上下左右/首尾移动、带选区移动、全选、复制、剪切、粘贴）。
    Edit(EditAction),

    /// 删除键上滑清空光标前文字（非组句态发给宿主执行）。
    ClearBeforeCursor,

    /// 向当前输入框发送换行/回车动作。
    InsertNewline,

    /// 触发系统输入法切换（iOS `advanceToNextInputMode()`）。
    AdvanceInputMode,

    /// 收起软键盘（工具栏「收起」按钮触发）。
    HideKeyboard,

    /// 打开宿主设置页（功能面板或工具栏「设置」触发）。
    OpenSettings,

    /// 启动宿主语音输入（工具栏「语音」触发）。
    OpenVoice,

    /// 打开快捷翻译条（工具栏「翻译」触发）。
    OpenTranslate,

    /// 打开剪贴板或常用语面板（在 Rust 剪贴板面板就绪前可由宿主兜底承接）。
    OpenClipboard {
        /// `true` 直接定位到常用语页签，`false` 定位到剪贴板页签。
        phrases_first: bool,
    },

    /// 把功能面板/定制工具栏就地修改的设置同步回宿主持久化（`key` 与安卓 `Settings.KEY_*` 一致）。
    SetSetting {
        /// 设置键名（如 `"traditional"`、`"haptic"`、`"key_popup"`、`"toolbar"`、`"arrangement"`）。
        key: String,

        /// 序列化后的设置值（布尔用 `"true"` / `"false"`，工具栏用逗号分隔名）。
        value: String,
    },

    /// 键盘高度调节反馈（`percent` 范围 70..=150，`commit` 为 `true` 时持久化）。
    SetHeightPercent {
        /// 目标高度百分比。
        percent: u16,

        /// 是否已完成本次拖动需要落盘。
        commit: bool,
    },

    /// 把指定文本写入系统剪贴板（拆词面板「复制」触发）。
    CopyToClipboard(String),

    /// 通知宿主本地剪贴板历史已修改（供跨设备剪贴板同步触发推送）。
    ClipboardChanged,

    /// 长按空格达到语音阈值，请求宿主启动按住说话识别（成功时宿主调用 `open_voice_panel(true, ...)`）。
    VoiceHoldStart,

    /// 语音面板取消 / 撤回本次录音。
    VoiceCancel,

    /// 语音面板结束录音（`act` 表示上屏后执行回车动作，`hide` 表示上屏后收起键盘）。
    VoiceFinish {
        /// 是否执行输入框回车动作（发送 / 搜索等）。
        act: bool,

        /// 上屏后是否收起键盘。
        hide: bool,
    },

    /// 提交剪贴板图片到输入框（输入框不收图片时放回系统剪贴板）。
    CommitImage(String),

    /// 将剪贴板图片保存到系统相册。
    SaveImage(String),

    /// 成对符号自动补右半边：上屏 `text` 并将光标左移 `back` 个字符落入中间。
    CommitPair {
        /// 成对符号文本（如 `"（）"` / `"“”"`）。
        text: String,

        /// 光标应退回的字符数（通常为 1）。
        back: u32,
    },

    /// 成对符号跳过右半边：若光标后正是该字符则跳过它，否则正常上屏。
    SkipCloser(String),

    /// 成对符号退格：若光标前后正是 `open` 和 `close` 则一起删除，否则正常退格 1 格。
    DeletePair {
        /// 左半边字符。
        open: String,

        /// 右半边字符。
        close: String,
    },

    /// 在候选条/提示栏显示一条短暂反馈文案（如删词结果）。
    ShowNotice(String),

    /// 非组句态按下删除键前通知宿主快照光标前文字（供紧随其后的上滑清空、下滑删整行与左拖删词完整撤销）。
    PrepareBackspace,

    /// 切换当前应用的游戏键盘开关（功能面板「游戏键盘」入口触发）。
    ToggleGameKeyboard,

    /// 删除键下滑删除光标前的整行（宿主读取光标前正文调用 `apply_delete_line` 执行删除并挂「撤销」）。
    DeleteLine,

    /// 删除键快速左划删除光标前的一个词（宿主读取光标前正文调用 `apply_delete_word` 执行删除并挂「撤销」）。
    DeleteWord,

    /// 删除键左拖在非组句态连续删 `u32` 格（宿主循环调用 `apply_delete_drag_step` 删除对应后缀）。
    DeleteDragStep(u32),

    /// 删除键左拖在非组句态松手结算（宿主读取当前光标前正文调用 `finish_delete_drag` 挂净删除「撤销」）。
    EndDeleteDrag,

    /// 顶部浮条（常用语编辑条 / 快捷翻译条）逻辑高度变化（点；`0` 表示已收起），宿主据此调整视图总高。
    TopBarHeightChanged(u32),

    /// 快捷翻译条停顿防抖到期，请求宿主按当前云端配置发送一次翻译。
    TranslateRequest {
        /// 递增请求序号（回传结果/失败时带回用于丢弃过期回包）。
        seq: u64,
        /// 待翻译原文。
        text: String,
        /// 源语种代码（`zh`/`en`/`ja`/`es`/`vi`/`de`）。
        source: String,
        /// 目标语种代码。
        target: String,
    },

    /// 快捷翻译条清空原文、取消或关闭时请求宿主作废在途翻译请求。
    TranslateCancel,

    /// 点击带动作的顶部提示条，回传宿主登记的 `action_id`（如打开对应设置页）。
    NoticeAction(String),

    /// 用户点击自绘验证码胶囊并上屏后，通知宿主将该验证码标记为已消费。
    OtpConsumed(String),
}
