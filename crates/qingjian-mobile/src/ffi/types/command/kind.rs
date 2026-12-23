//! C ABI 命令类型：宿主取出一条命令后按它决定读哪些字段。

/// 一条宿主命令的类型。
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QjCommandKind {
    /// 队列已空。
    None = 0,

    /// 向输入框提交 UTF-8 文本（读 `text_ptr` / `text_len`）。
    CommitText = 1,

    /// 向输入框光标前删除 `delete_count` 个字符。
    DeleteBackward = 2,

    /// 向输入框插入换行。
    InsertNewline = 3,

    /// 切换下一个系统输入法（地球键）。
    AdvanceInputMode = 4,

    /// 按字符数移动光标（读 `cursor_delta`）。
    MoveCursor = 5,

    /// 删除键上滑清空光标前文字。
    ClearBeforeCursor = 6,

    /// 收起软键盘。
    HideKeyboard = 7,

    /// 文本编辑板动作（读 `edit_op` 与 `edit_selecting`）。
    EditAction = 8,

    /// 打开宿主设置页。
    OpenSettings = 9,

    /// 启动语音输入。
    OpenVoice = 10,

    /// 打开快捷翻译条。
    OpenTranslate = 11,

    /// 打开剪贴板或常用语面板（`edit_selecting != 0` 表示定位到常用语）。
    OpenClipboard = 12,

    /// 把功能面板/定制工具栏就地修改的设置同步回宿主（`text_ptr`/`text_len` 为 `key=value`）。
    SetSetting = 13,

    /// 键盘高度百分比调整（`delete_count` 为目标百分比，`edit_selecting != 0` 表示需要持久化）。
    SetHeightPercent = 14,

    /// 把指定 UTF-8 文本写入系统剪贴板（读 `text_ptr` / `text_len`）。
    CopyToClipboard = 15,

    /// 本地剪贴板历史发生删除/清空变更，通知宿主同步。
    ClipboardChanged = 16,

    /// 长按空格请求宿主启动按住说话识别。
    VoiceHoldStart = 17,

    /// 语音面板撤回取消本次录音。
    VoiceCancel = 18,

    /// 语音面板结束录音（`edit_op != 0` 执行回车动作，`edit_selecting != 0` 收起键盘）。
    VoiceFinish = 19,

    /// 提交剪贴板图片（`text_ptr`/`text_len` 为图片路径）。
    CommitImage = 22,

    /// 保存剪贴板图片到相册（`text_ptr`/`text_len` 为图片路径）。
    SaveImage = 23,

    /// 成对符号自动补全（`text_ptr`/`text_len` 为成对文本，`delete_count` 为退格数）。
    CommitPair = 24,

    /// 成对符号跳过右半边（`text_ptr`/`text_len` 为右半边字符）。
    SkipCloser = 25,

    /// 成对符号成对退格（`text_ptr`/`text_len` 为两字符拼接 `open+close`）。
    DeletePair = 26,

    /// 在候选条/提示栏展示一条短暂提示文案（如删词结果）。
    ShowNotice = 28,

    /// 非组句态按下删除键前通知宿主快照光标前文字，供上滑清空完整撤销。
    PrepareBackspace = 29,

    /// 切换当前应用的游戏键盘开关。
    ToggleGameKeyboard = 30,

    /// 删除键下滑删除光标前的整行（宿主读取光标前正文调用 `qj_mobile_apply_delete_line`）。
    DeleteLine = 31,

    /// 删除键快速左划删除光标前的一个词（宿主读取光标前正文调用 `qj_mobile_apply_delete_word`）。
    DeleteWord = 32,

    /// 删除键左拖在非组句态连续删 `delete_count` 格（宿主循环调用 `qj_mobile_apply_delete_drag_step`）。
    DeleteDragStep = 33,

    /// 删除键左拖在非组句态松手结算（宿主读取光标前正文调用 `qj_mobile_finish_delete_drag`）。
    EndDeleteDrag = 34,

    /// 顶部自绘浮条逻辑高度变化（`delete_count` 为新的高度点数，0 表示已关闭）。
    TopBarHeightChanged = 35,

    /// 快捷翻译条防抖到期请求发送云端翻译（`text_ptr`/`text_len` 为 `"{seq}\t{source}\t{target}\t{text}"`）。
    TranslateRequest = 36,

    /// 快捷翻译条清空原文、取消或关闭，通知宿主作废在途翻译请求。
    TranslateCancel = 37,

    /// 点击带动作的顶部提示条，回传 `action_id`（读 `text_ptr`/`text_len`）。
    NoticeAction = 38,

    /// 用户点击自绘验证码胶囊并填入验证码后，回传验证码通知宿主记已消费。
    OtpConsumed = 39,
}
