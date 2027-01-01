package app.qingjian.inputmethod.core

/** Rust 侧（apps/android/core）的 JNI 入口。句柄只在主线程用。 */
internal object Native {
    init {
        System.loadLibrary("qingjian_android")
    }

    /** 日志接到 logcat 并写进 [logDir]，见 [AppLog]。 */
    external fun initLogging(logDir: String)

    external fun setVerboseLog(on: Boolean)

    /** [level]：0 错误、1 警告、2 信息、其余调试。 */
    external fun log(level: Int, message: String)

    /** 失败返回 0，原因在 logcat（标签 qingjian）。 */
    external fun create(dataDir: String, userDir: String): Long

    /** 轻量辅助服务句柄（仅语音与快捷翻译，不加载词库、章句模型与候选条字体库）；失败返回 0。 */
    external fun createService(dataDir: String, userDir: String): Long

    /** 「青简翻译」用的轻量句柄（只能 setCloud / translate / pollTranslation / destroy）；[language] 是学习语言代码。失败返回 0。 */
    external fun createTranslation(dataDir: String, userDir: String, language: String): Long

    external fun destroy(handle: Long)

    external fun push(handle: Long, codePoint: Int): String?

    external fun backspace(handle: Long, repeat: Boolean): String?

    /** 滑完一笔（`{points, keys}` 的 JSON，像素）：解出的字母进组句，回一帧。 */
    external fun swipe(handle: Long, input: String): String?

    /** 只解码不进组句，回字母串（解不出是空串）。 */
    external fun decodeSwipe(handle: Long, input: String): String?

    external fun select(handle: Long, index: Int): String?

    /** 展开面板的「全部 / 单字」：切换这段组句的单字模式。 */
    external fun toggleSingleChars(handle: Long): String?

    /** 点了拼音行第 [index] 个字之后：拼音里的光标挪过去。 */
    external fun moveCaret(handle: Long, index: Int): String?

    external fun selectTranslation(handle: Long, index: Int, sense: Int): String?

    external fun forget(handle: Long, index: Int): String?

    external fun commitRaw(handle: Long): String?

    external fun clear(handle: Long): String?

    /** 删掉组句里光标前的一个音节（拖删「中文逐字」开着时的一步）。 */
    external fun deleteSyllable(handle: Long): String?

    /** 删除键上划清掉了光标前的 [text]（壳已经删了）：帧里放一个「撤销」，选它原样放回。 */
    external fun cleared(handle: Long, text: String): String?

    /** 候选条上放着上屏名字后的电话邮箱、或清空后的「撤销」：删除键、重输键先只收起它们。 */
    external fun hasOffer(handle: Long): Boolean

    /** 九宫格方案开关；[fourteen] 是十四键（同一个方案，只换并键的码）。 */
    external fun setNineKey(handle: Long, on: Boolean, fourteen: Boolean): String?

    external fun pin(handle: Long, alternative: String): String?

    external fun setEnglishMode(handle: Long, on: Boolean): String?

    external fun setZhuyin(handle: Long, on: Boolean): String?

    /** 双拼方案（空串为全拼）与 preedit 是否显示敲的键。 */
    external fun setShuangpin(handle: Long, scheme: String, rawPreedit: Boolean): String?

    /** 五笔开关；[mixed] 时拼音也开着（混输）；[clearOnEmpty] 单用五笔时满码空码再敲字母清掉错码。 */
    external fun setWubi(handle: Long, on: Boolean, mixed: Boolean, clearOnEmpty: Boolean): String?

    /** 形码方案开关（`wubi86` 或自定义方案 id）；[mixed] 混输；[clearOnEmpty] 空码清码。 */
    external fun setCodeScheme(
        handle: Long,
        on: Boolean,
        scheme: String,
        mixed: Boolean,
        clearOnEmpty: Boolean,
    ): String?

    external fun setOptions(handle: Long, options: String): String?

    external fun punctuate(handle: Long, c: Char): String?

    /** 成对符号：符号要上屏前问一次；回 `insert:<退几格>:<文本>`、`skip:<右半边>`，照常上屏回 null。 */
    external fun pairPunctuation(handle: Long, text: String, english: Boolean): String?

    /** 没在组句时的退格：刚补完一对时回这一对（两个字），否则 null。 */
    external fun pairBackspace(handle: Long): String?

    /** 日语罗马音模式开关：开着时敲键、选词走 Core 的罗马音缓冲区。 */
    external fun setJapanese(handle: Long, on: Boolean): String?

    /** 繁体输出开关；字形按键盘选项里的。 */
    external fun setTraditional(handle: Long, on: Boolean): String?

    /** 组句中按空格：注音缺声调时是一声，否则上屏第一个候选。 */
    external fun space(handle: Long): String?

    /** 不在组句时按光标前的文字给补全（邮箱后缀），放在帧的候选里。 */
    external fun complete(handle: Long, beforeCursor: String): String?

    external fun reset(handle: Long)

    /** 画最新一帧的候选条，返回尺寸与可点区域的 JSON；[highlighted] 为负不高亮，[visibleWidth] 以内的候选记成看到过（生词本次数）。画不出来返回 null。 */
    external fun renderStrip(handle: Long, highlighted: Int, scale: Float, dark: Boolean, visibleWidth: Int): String?

    /** 候选条换主题（内置主题 id）与字号档（[textScale] 是候选字与译文一起的倍数）。 */
    external fun setAppearance(handle: Long, theme: String, textScale: Float)

    /** 内置主题列表的 JSON（`[{id, name}]`），按 PC 设置程序的顺序。 */
    external fun themes(): String?

    /** 主题在深 / 浅色下的键盘配色（JSON，颜色是 ARGB）；没有这个主题时给缺省主题的。 */
    external fun keyboardPalette(theme: String, dark: Boolean): String?

    /** 主题预览：前 8 字节是宽、高（大端），后面是预乘 RGBA；画不出为 null。渲染器不能跨线程，固定在一条线程上调。 */
    external fun themePreview(theme: String, dark: Boolean, scale: Float, textScale: Float): ByteArray?

    /** 把上次 [renderStrip] 的像素（预乘 RGBA）拷进直接缓冲区；缓冲区不够大返回 false。 */
    external fun copyStrip(handle: Long, buffer: java.nio.ByteBuffer): Boolean

    /** 符号 / 表情面板目录的 JSON（[{group, name, items}]），不要句柄；出错返回 null。 */
    external fun panelCatalog(): String?

    /** 剪贴板操作（[request] 是 `{"op":…}` 的 JSON），回操作之后的列表 JSON（[{text, image}]）；[limit] 是最大条数。 */
    external fun clipboard(userDir: String, request: String, limit: Int): String?

    /** 没起名时的默认设备名。 */
    external fun clipboardSyncDefaultName(userDir: String, chinese: Boolean): String?

    /** 开始局域网同步（已开着就重开），成功回真。 */
    external fun clipboardSyncStart(userDir: String, name: String, model: String, limit: Int): Boolean

    external fun clipboardSyncStop()

    /** 设备 id 和监听端口（JSON），注册 NSD 用。 */
    external fun clipboardSyncInfo(): String?

    external fun clipboardSyncFound(deviceId: String, name: String, model: String, address: String)

    external fun clipboardSyncGone(deviceId: String)

    /** 本机剪贴板内容变了，推给在线的设备。 */
    external fun clipboardSyncChanged()

    /** 等下一个同步事件（JSON），超时回 null。 */
    external fun clipboardSyncPoll(timeoutMillis: Int): String?

    /** 已配对和附近的设备（JSON）。 */
    external fun clipboardSyncDevices(): String?

    /** 设备页开了或关了。 */
    external fun clipboardSyncWatch(watching: Boolean)

    /** 显示配对码：生成一个新码。 */
    external fun clipboardSyncBeginPairing(): String?

    external fun clipboardSyncCancelPairing()

    /** 输入配对码去连对方，结果走事件；地址写错回假。 */
    external fun clipboardSyncJoin(address: String, code: String): Boolean

    external fun clipboardSyncUnpair(deviceId: String)

    /** 记一张复制的图片，回操作之后的列表 JSON。 */
    external fun clipboardAddImage(userDir: String, bytes: ByteArray, extension: String, limit: Int): String?

    /** 常用语操作（[request] 是 `{"op":…}` 的 JSON），回操作之后的整页 JSON（{groups, phrases}）。 */
    external fun phrases(userDir: String, request: String): String?

    /** 常用语编辑的规则（{default_group, max_code}），不要句柄。 */
    external fun phraseRules(): String?

    /** 剪贴板卡片的代码显示 JSON（{code, spans: [[起, 止, 种类]]}，UTF-16 偏移），不要句柄。 */
    external fun codeView(text: String): String?

    /** Core 验证码识别 JSON（{code, contextual}）；没有匹配时返回 null。 */
    external fun detectOtp(text: String): String?

    /** 拆词：一段文字切成可点选的小块（JSON 字符串数组）。 */
    external fun textPieces(handle: Long, text: String): String?

    /** 常用语改过之后重挂带输入码的那些。 */
    external fun reloadPhrases(handle: Long, userDir: String)

    /** 接上（[settings] 是含密钥的配置 JSON）或断开（null）云端，返回接没接上。 */
    external fun setCloud(handle: Long, settings: String?): Boolean

    /** 开（[settings] 是含密钥的配置 JSON）或关（null）释义兜底，返回开没开上。 */
    external fun setGlossFill(handle: Long, settings: String?): Boolean

    /** 这段组句的光标前后文（云联想用），组句开头交一次。 */
    external fun setSurrounding(handle: Long, before: String, after: String)

    /** 云联想结果插进候选后的一帧 JSON；没有新结果为 null。 */
    external fun pollPrediction(handle: Long): String?

    /** 快捷翻译发一条；没接云端或文字为空返回 false。 */
    external fun translate(handle: Long, text: String): Boolean

    /** 快捷翻译按指定双向语言对（[source] ⇄ [target]）发一条；语种无效、两端相同、没接云端或文字为空返回 false。 */
    external fun translateBetween(handle: Long, text: String, source: String, target: String): Boolean

    /** 译文：null 是还没到，空串是模型没给出内容。 */
    external fun pollTranslation(handle: Long): String?

    external fun cancelTranslation(handle: Long)

    /** 上屏记不记进输入统计；工具框（快捷翻译、常用语编辑）开着时关。 */
    external fun setMetered(handle: Long, metered: Boolean)

    /** 私密输入：应用声明不要学习的输入框里不学习、不记统计与生词、不发云端。 */
    external fun setPrivate(handle: Long, private: Boolean)

    /**
     * 通讯录（`[{"name":…,"details":[…]}]`，空数组即关掉）：名字并进候选，[details] 是上屏名字后给不给电话、邮箱。
     * 返回收进来的名字数，出错 -1。
     */
    external fun setContacts(handle: Long, contacts: String, details: Boolean): Int

    /** 测试连接，阻塞到有结果（请求自带超时），只能在后台线程调；回 `{ok, message}`。 */
    external fun cloudTest(settings: String): String?

    /** 键盘设置页的选项清单与缺省值（{fuzzy, learning_languages, traditional_variants, …}），不要句柄。 */
    external fun settingChoices(): String?

    /** 算式里按了 [c]：回要交给 [push] 的字符（× ÷ 换成 * /），不是算式字符回 0。 */
    external fun expressionChar(c: Char): Char

    /** 光标前最后一个字是 [c] 时可能是一道算式的结尾，才去问补全。 */
    external fun mayEndCalculation(c: Char): Boolean

    /** 双拼方案列表的 JSON（[{key, label}]），不要句柄。 */
    external fun shuangpinChoices(): String?

    /** 一个双拼方案每个键的声韵母（[{key, initial, finals}]），不要句柄。 */
    external fun shuangpinKeycaps(scheme: String): String?

    /** 支持自定义双拼方案的键帽查询（扫描 [userDir]/schemes/）。 */
    external fun shuangpinKeycapsIn(userDir: String, scheme: String): String?

    /** 双拼与形码方案管理（`{"import":"...","id_hint":"...","remove":"..."}`），返回 `{shuangpin, code, message, imported_id, imported_kind}`。 */
    external fun schemes(dataDir: String, userDir: String, request: String): String?

    /** 一个 emoji 的五档肤色（JSON 数组）；不能接肤色是空数组，出错返回 null。 */
    external fun skinTones(text: String): String?

    /** 「符号」或「表情」组的「常用」该显示的条目（JSON 数组），用过的在前；出错返回 null。 */
    external fun panelCommon(userDir: String, group: String): String?

    /**
     * 光标前那个「词」有多长（按 UTF-16 单位算，与 `deleteSurroundingText` 一致），删一词手势按它定边界。
     *
     * 实现在 `qingjian_core::text::word_tail_length`，各平台共用一份，别在壳里再写一遍。
     */
    external fun wordTailLength(text: String): Int

    /** 「删整行」要从光标前往回删多少个字符（按 UTF-16 计）。 */
    external fun lineTailLength(text: String): Int

    /** 这个字符算不算「一个词里的字符」，与 [wordTailLength] 同一套规则。 */
    external fun isWordChar(c: Char): Boolean

    /** 是不是汉字（含扩展区、兼容区）。与 Rust 的 `text::is_han` 同一份规则。 */
    external fun isHan(c: Char): Boolean

    /** 面板里点了一格，记一次使用（[userDir] 里的 panel-usage.tsv）。 */
    external fun recordPanelUse(userDir: String, item: String)

    /** 输入统计（今天、近 7 天、累计）的 JSON，读 [userDir] 里的统计文件；出错返回 null。 */
    external fun usageStats(userDir: String): String?

    /** 统计详情页的 JSON（[language] 是学习语言的代码，等级表在 [dataDir]）；出错返回 null。 */
    external fun statsDetail(dataDir: String, userDir: String, language: String): String?

    /** 生词本：按 [request]（`{language, filter, level, change}` 的 JSON）先改再列，回汇总与筛出的词条；出错返回 null。 */
    external fun vocabulary(dataDir: String, userDir: String, request: String): String?

    /** 导出数据要打包的文件（JSON：[{name, path}]）；出错返回 null。 */
    external fun learningFiles(userDir: String): String?

    /** 删掉输入习惯（[habits]）与生词本（[vocabulary]）的文件，回删掉几个，出错 -1。调之前要先卸下开着的引擎。 */
    external fun clearLearning(userDir: String, habits: Boolean, vocabulary: Boolean): Int

    /** 词库页：按 [request]（`{import}` 或 `{remove}` 的 JSON，都不带只列）先导入或删除再列，回领域词库、导入的词库与一句结果；出错返回 null。 */
    external fun dictionaries(dataDir: String, userDir: String, request: String): String?

    /**
     * 词库页「可下载的」两组：按 [request]（`{fetch}`、`{download}`、`{cancel}`、`{remove}` 的 JSON，都不带只报进度）
     * 取清单、开始或取消下载、删掉装好的，回清单、每本的状态与刚装好的；出错返回 null。下载在后台线程，这里马上返回。
     */
    external fun downloads(userDir: String, request: String): String?

    /** 学习语言 [language]（代码，如 `ja`）有没有释义表（随包的或下载的）；首页据此提示去下载。 */
    external fun hasGlossary(dataDir: String, userDir: String, language: String): Boolean

    /** 读取本地缓存的检查更新状态（不联网），回 `{dev, due, checked_at, available, passive_available}` JSON。 */
    external fun updateStatus(userDir: String, currentVersion: String, autoCheck: Boolean, channel: String): String?

    /** 阻塞检查一次更新并落盘（只能在后台线程调），回 `{status, available, error}` JSON。 */
    external fun checkUpdate(userDir: String, currentVersion: String, channel: String): String?

    /** 识别出的一段文字上屏（Core 转繁体、记历史与统计），回一帧。 */
    external fun commitVoice(handle: Long, text: String): String?

    /** 按「语音识别」设置换识别方（[settings] 为 null 是没配）。 */
    external fun setVoice(handle: Long, settings: String?)

    /** 「语音识别」页的测试连接，阻塞到有结果，只能在后台线程调；回 `{ok, message}`。 */
    external fun voiceTest(settings: String): String?

    /** Rust 侧的识别方（云端、离线模型）能不能用。 */
    external fun voiceAvailable(handle: Long): Boolean

    /** Rust 侧识别开始一段；之后交的录音是 [sampleRate] 的单声道 16 位 PCM。 */
    external fun voiceStart(handle: Long, sampleRate: Int)

    external fun voiceFeed(handle: Long, samples: ShortArray)

    /** 说完了，等最终结果。 */
    external fun voiceFinish(handle: Long)

    external fun voiceCancel(handle: Long)

    /** 识别的一件事（`{kind, text}`，kind 是 partial / final / error）；没有为 null。 */
    external fun pollVoice(handle: Long): String?

    /** 创建全自绘移动端键盘句柄（`qingjian-mobile`）；失败返回 0。 */
    external fun mobileCreate(
        dataDir: String,
        userDir: String,
        widthPt: Float,
        heightPt: Float,
        scale: Float,
        fullWidthPunct: Boolean,
        heightPercent: Int,
        dark: Boolean,
        mode: Int,
    ): Long

    external fun mobileDestroy(handle: Long)

    /** 当前画布像素尺寸，打包为 `(width << 32) | height`。 */
    external fun mobileSize(handle: Long): Long

    external fun mobileResize(
        handle: Long,
        widthPt: Float,
        heightPt: Float,
        scale: Float,
        fullWidthPunct: Boolean,
        heightPercent: Int,
    )

    external fun mobileSetAppearance(handle: Long, themeId: String, dark: Boolean)

    external fun mobileSetReturnLabel(handle: Long, label: String)

    external fun mobileSetTraditional(handle: Long, enabled: Boolean)

    external fun mobileSetMode(handle: Long, mode: Int): Boolean

    external fun mobileSetOptions(handle: Long, optionsJson: String): Boolean

    external fun mobileSetShuangpin(handle: Long, scheme: String, rawPreedit: Boolean, showHints: Boolean): Boolean

    external fun mobileSetWubi(handle: Long, mixed: Boolean, clearOnEmpty: Boolean): Boolean

    external fun mobileSetCodeScheme(handle: Long, scheme: String, mixed: Boolean, clearOnEmpty: Boolean): Boolean

    external fun mobileSetEnglishCandidates(handle: Long, enabled: Boolean)

    external fun mobileSetGestureConfig(
        handle: Long,
        flickSymbols: Boolean,
        flickClear: Boolean,
        spaceCursor: Boolean,
        swipeInput: Boolean,
    )

    external fun mobileSetDeleteGestures(
        handle: Long,
        flickDeleteLine: Boolean,
        flickDeleteWord: Boolean,
        byCharChinese: Boolean,
        byCharEnglish: Boolean,
    )

    external fun mobileSetLanguage(
        handle: Long,
        language: String,
        partner: String,
        keepChinese: Boolean,
    ): Boolean

    external fun mobileSetFlickDownEdit(handle: Long, enabled: Boolean)

    external fun mobileSetLayoutPrefs(
        handle: Long,
        thumbSide: Int,
        longPressUpper: Boolean,
    )

    external fun mobileSetShowPeriodKey(handle: Long, enabled: Boolean)

    external fun mobileSetSplitConfig(
        handle: Long,
        mode: Int,
        duplicateKeys: Boolean,
        gapPercent: Int,
    )

    external fun mobileSetSplitSuppressed(handle: Long, suppressed: Boolean)

    external fun mobileSetToolbar(handle: Long, csv: String?)

    external fun mobileSetSymbolPrefs(
        handle: Long,
        nineKeyPunct: String?,
        commonSymbols: String?,
        pinCommonSymbols: Boolean,
    )

    /** 符号自定义页的缺省内容、快捷添加候选与上限，JSON 对象 `{nine_key, common}`。 */
    external fun symbolPresetsJson(): String

    external fun mobileSetQuickToggles(
        handle: Long,
        haptic: Boolean,
        keyPopup: Boolean,
        fullscreenAdapt: Boolean,
        keepChinese: Boolean,
    )

    external fun mobileSetGameKeyboard(handle: Long, state: Int)

    external fun mobileSettle(handle: Long): Boolean

    external fun mobileVoiceHoldFallback(handle: Long): Boolean

    external fun mobileIsResizing(handle: Long): Boolean

    external fun mobileOnResizeDrag(handle: Long, deltaPx: Float, done: Boolean): Boolean

    external fun mobileRefreshClipboard(handle: Long): Boolean

    external fun mobileReloadPhrases(handle: Long): Boolean

    external fun mobileSetVoiceHoldSpace(handle: Long, enabled: Boolean)

    external fun mobileOpenVoicePanel(handle: Long, holding: Boolean, actionLabel: String)

    external fun mobileCloseVoicePanel(handle: Long)

    external fun mobilePushVoiceLevel(handle: Long, level: Float): Boolean

    external fun mobileSetVoiceRecognizing(handle: Long, recognizing: Boolean): Boolean

    external fun mobileSetInputContext(
        handle: Long,
        directInput: Boolean,
        plainPunctuation: Boolean,
        privateInput: Boolean,
        numbers: Boolean,
    )

    external fun mobileSetHasSelection(handle: Long, hasSelection: Boolean): Boolean

    external fun mobileSetToolsReplaced(handle: Long, replaced: Boolean): Boolean

    external fun mobileAcceptsInlineSuggestions(handle: Long): Boolean

    external fun mobileHasOpenPanel(handle: Long): Boolean

    external fun mobileClosePanel(handle: Long): Boolean

    external fun mobileHasTopBar(handle: Long): Boolean

    external fun mobileOpenTranslateBar(handle: Long, source: String, target: String): Boolean

    external fun mobileCloseTopBar(handle: Long, confirmTranslate: Boolean): Boolean

    external fun mobileSetTranslateResult(handle: Long, seq: Long, translated: String): Boolean

    external fun mobileSetTranslateError(handle: Long, seq: Long, message: String): Boolean

    external fun mobileOpenClipboardPanel(handle: Long, phrasesFirst: Boolean)

    external fun mobileOpenFunctionsPanel(handle: Long, tab: Int)

    external fun mobileSetNativeChoicePopup(handle: Long, enabled: Boolean)

    external fun mobileChoicePopupJson(handle: Long): String?

    /** 投递触摸事件，返回打包后的 64 位结果（bit0=haptic, bit1=render, bit2=cmds, high32=nextTickMs）。 */
    external fun mobileOnTouch(
        handle: Long,
        pointerId: Int,
        phase: Int,
        x: Float,
        y: Float,
        timeMs: Long,
    ): Long

    external fun mobileOnTick(handle: Long, nowMs: Long): Long

    /** 取出下一条宿主命令（`C:<text>` / `B:<count>` / `N` / `G`），空返回 null。 */
    external fun mobileNextCommand(handle: Long): String?

    /** 读取当前组句的拼音/假名串（不在组句返回 null，供同步输入框 inline composing）。 */
    external fun mobilePreedit(handle: Long): String?

    /** 脏矩形渲染并经 `AndroidBitmap_lockPixels` 零拷贝直写进 `bitmap`，脏区 `[x, y, w, h]` 填入 `outDirty`。 */
    external fun mobileRenderToBitmap(
        handle: Long,
        bitmap: android.graphics.Bitmap,
        outDirty: IntArray,
    ): Boolean

    /** API 29+ 双缓冲 `HardwareBuffer` 零拷贝直写；返回 `1` 已写、`0` 无变化、`-1` 失败需降级。 */
    external fun mobileRenderToHardwareBuffer(
        handle: Long,
        hardwareBuffer: android.hardware.HardwareBuffer,
        extraX: Int,
        extraY: Int,
        extraW: Int,
        extraH: Int,
        outDirty: IntArray,
    ): Int

    external fun mobileReset(handle: Long)

    external fun mobileSetTextScales(handle: Long, textScale: Float, keyTextScale: Float)

    external fun mobileSetClipboardLimit(handle: Long, limit: Int)

    external fun mobileSetCodeHighlight(handle: Long, enabled: Boolean)

    external fun mobileShowNotice(
        handle: Long,
        message: String,
        actionId: String,
        durationMs: Long,
        nowMs: Long,
    ): Long

    external fun mobileHideNotice(handle: Long): Boolean

    external fun mobileHasNotice(handle: Long): Boolean

    external fun mobileTriggerSyncNeon(
        handle: Long,
        phase: String,
        speedBytesPerSec: Long,
        animated: Boolean,
        nowMs: Long,
    ): Long

    external fun mobileCloseImagePreview(handle: Long): Boolean

    external fun mobileHasImagePreview(handle: Long): Boolean

    external fun mobileCommitVoice(handle: Long, text: String): String?

    external fun mobileSetCloud(handle: Long, settingsJson: String?): Boolean

    external fun mobileSetGlossFill(handle: Long, settingsJson: String?): Boolean

    external fun mobileSetMetered(handle: Long, metered: Boolean)

    external fun mobileSetSurrounding(handle: Long, before: String, after: String)

    external fun mobilePredictionActive(handle: Long): Boolean

    external fun mobilePollPrediction(handle: Long): Boolean

    external fun mobileSetCodeInputMode(handle: Long, enabled: Boolean)

    external fun mobileOfferUndoClear(handle: Long, text: String)

    external fun mobileSetBeforeBackspace(handle: Long, text: String?)

    external fun mobileApplyDeleteLine(handle: Long, remaining: String): String?

    external fun mobileApplyDeleteWord(handle: Long, remaining: String): String?

    external fun mobileApplyDeleteDragStep(handle: Long, remaining: String): String?

    external fun mobileFinishDeleteDrag(handle: Long, nowBeforeCursor: String): Boolean

    external fun mobileComplete(handle: Long, beforeCursor: String): Boolean

    external fun mobileSetContacts(handle: Long, contactsJson: String, details: Boolean): Int

    external fun mobileMemoryWarning(handle: Long)

    /** 导出当前画面无障碍节点 JSON（TalkBack 按需查询）。 */
    external fun mobileAccessibilityNodes(handle: Long): String?

    /** 运行 M2 实机基准（真实词库 + `AndroidBitmap_lockPixels` 零拷贝贴屏），返回指标文本。 */
    external fun mobileBench(
        dataDir: String,
        userDir: String,
        widthPt: Float,
        heightPt: Float,
        scale: Float,
        dark: Boolean,
        bitmap: android.graphics.Bitmap,
    ): String?
}
