package app.qingjian.inputmethod.service

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.SharedPreferences
import android.content.res.Configuration
import android.inputmethodservice.InputMethodService
import android.os.Build
import android.os.Bundle
import android.view.KeyEvent
import android.view.View
import android.view.WindowInsets
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InlineSuggestionsRequest
import android.view.inputmethod.InlineSuggestionsResponse
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.LinearLayout
import android.widget.Toast
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.candidates.CandidateBarView
import app.qingjian.inputmethod.clipboard.ClipboardWatcher
import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import app.qingjian.inputmethod.clipboard.sync.NeonEdgeView
import app.qingjian.inputmethod.contacts.ContactsSync
import app.qingjian.inputmethod.core.AppLog
import app.qingjian.inputmethod.core.Engine
import app.qingjian.inputmethod.core.frame.Candidate
import app.qingjian.inputmethod.core.store.ClipboardStore
import app.qingjian.inputmethod.core.store.PhraseItem
import app.qingjian.inputmethod.core.store.Shuangpin
import app.qingjian.inputmethod.keyboard.RustKeyboardView
import app.qingjian.inputmethod.keyboard.ShiftState
import app.qingjian.inputmethod.keyboard.closePanel
import app.qingjian.inputmethod.keyboard.closeTopBar
import app.qingjian.inputmethod.keyboard.hasOpenPanel
import app.qingjian.inputmethod.keyboard.hasTopBar
import app.qingjian.inputmethod.keyboard.layout.Key
import app.qingjian.inputmethod.keyboard.layout.KeyboardLayout
import app.qingjian.inputmethod.keyboard.onCursorMovedAway
import app.qingjian.inputmethod.keyboard.onMemoryWarning
import app.qingjian.inputmethod.keyboard.openClipboardPanel
import app.qingjian.inputmethod.keyboard.refreshClipboard
import app.qingjian.inputmethod.keyboard.refreshCompletions
import app.qingjian.inputmethod.keyboard.reloadPhrases
import app.qingjian.inputmethod.keyboard.resetSession
import app.qingjian.inputmethod.keyboard.resumeSession
import app.qingjian.inputmethod.keyboard.setContacts
import app.qingjian.inputmethod.keyboard.setGameKeyboard
import app.qingjian.inputmethod.keyboard.setHasSelection
import app.qingjian.inputmethod.keyboard.setInputContext
import app.qingjian.inputmethod.keyboard.syncCloud
import app.qingjian.inputmethod.panel.CursorMove
import app.qingjian.inputmethod.panel.CursorMover
import app.qingjian.inputmethod.panel.PanelActions
import app.qingjian.inputmethod.panel.PanelKind
import app.qingjian.inputmethod.panel.editor.FloatingEditor
import app.qingjian.inputmethod.service.input.Composer
import app.qingjian.inputmethod.service.input.KeyboardGestures
import app.qingjian.inputmethod.service.input.Language
import app.qingjian.inputmethod.service.input.enterLabel
import app.qingjian.inputmethod.service.input.wantsDirectInput
import app.qingjian.inputmethod.service.input.wantsNumbers
import app.qingjian.inputmethod.service.input.wantsPlainPunctuation
import app.qingjian.inputmethod.service.input.wantsPrivacy
import app.qingjian.inputmethod.settings.BottomAction
import app.qingjian.inputmethod.settings.GameKeyboard
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.ToolbarTool
import app.qingjian.inputmethod.settings.home.MainActivity
import app.qingjian.inputmethod.translate.QuickTranslate
import app.qingjian.inputmethod.verification.Presenter
import app.qingjian.inputmethod.voice.VoiceInput
import org.json.JSONObject

/** 输入法服务：管生命周期、设置与视图，输入逻辑在 [Composer]。 */
class QingjianInputMethodService :
    InputMethodService(), Composer.Host, CandidateBarView.Listener, PanelActions,
    GameMode.Host {
    internal lateinit var engine: Engine
    internal lateinit var composer: Composer
    internal var panel: InputPanel? = null
    internal var rustKeyboard: RustKeyboardView? = null
    internal var rustRoot: LinearLayout? = null
    internal var rustInlineSuggestions: InlineSuggestionsHost? = null
    internal var rustNotice: RustNoticeStrip? = null
    internal var rustPreview: RustImagePreview? = null
    internal var rustBottomInset: Int = -1
    /** 删除键按下前快照的光标前文字（上滑清空后撤销可完整恢复含首删字在内的全文）。 */
    internal var beforeRustBackspace: String? = null
    internal val verification = Presenter(this, { rustInlineSuggestions ?: panel?.inlineSuggestions }, { editor != null || rustKeyboard?.hasTopBar() == true })
    internal val rustTranslate by lazy { RustTranslateBridge(engine) { rustKeyboard } }

    internal val game = GameMode(this, this)

    internal lateinit var cloud: CloudServices

    /** 当前输入框的回车键文字，见 [enterLabel]。 */
    internal var enterLabel: String? = null

    /** 回车键发送消息开关缓存（#1036），随设置变更热同步。 */
    internal var enterSendsMessage: Boolean = false

    /** 仅在影响键盘绘制/尺寸的系统配置变化时重建输入视图（#1199），见 [UiConfigKey]。 */
    internal var lastConfigKey: UiConfigKey? = null

    /** 候选条上最新的拼音与候选，展开候选时交给 [CandidateGrid][app.qingjian.inputmethod.candidates.CandidateGrid]。 */
    private var shownPreedit = ""
    private var shownCandidates: List<Candidate> = emptyList()

    /** 拖动调高度开始时的百分比；拖动中不为 null。 */
    private var resizeFrom: Int? = null

    /** 就地改设置会重建键盘，重建完重新打开这个面板。 */
    internal var reopenPanel: PanelKind? = null

    private val clipboardWatcher by lazy { ClipboardWatcher(this) }

    internal var neon: NeonEdgeView? = null

    /** 同步的事件：键盘边缘亮灯，收到内容后开着的剪贴板面板重读。 */
    private val syncListener = object : ClipboardSync.Listener {
        override fun onSyncEvent(type: String, event: JSONObject) {
            val glow = neon?.takeIf { ClipboardSync.neonEnabled(this@QingjianInputMethodService) }
            when (type) {
                "started" -> glow?.start()
                "progress" -> glow?.speed(event.optLong("speed"))
                "finished" -> {
                    glow?.finish(true)
                    panel?.refreshClipboard()
                    rustKeyboard?.refreshClipboard()
                }
                "failed" -> glow?.finish(false)
            }
        }
    }

    /** 浮在键盘上方接管打字的编辑条（常用语编辑框、快捷翻译）；null 是没开。 */
    private lateinit var editors: FloatingEditors
    internal val editor: FloatingEditor? get() = if (::editors.isInitialized) editors.current else null

    private lateinit var quickTranslate: QuickTranslate

    /** 语音输入：长按空格、工具栏话筒、全面屏底栏的语音键都进它。 */
    internal lateinit var voice: VoiceInput

    /** 返回键关了面板，它的抬起也要吞掉。 */
    private var backConsumed = false

    /** 编辑板的选区与方向键（[PanelActions.moveCursor] 等），见 [CursorMover]。 */
    internal val cursor = CursorMover()

    /** 键盘手势的落点（键、滑行、删除键拖删、空格语音），见 [KeyboardGestures]。 */
    internal lateinit var gestures: KeyboardGestures

    /** 自己写设置（拖完高度）时不重建键盘。 */
    internal var writingSettings = false

    override fun writeSettings(block: () -> Unit) {
        writingSettings = true
        try {
            block()
        } finally {
            writingSettings = false
        }
    }

    private val settingsListener = SharedPreferences.OnSharedPreferenceChangeListener { _, key ->
        onSettingChanged(key)
    }

    /** 通讯录里的名字（设置里开了才读）。 */
    internal lateinit var contacts: ContactsSync

    override fun onCreate() {
        super.onCreate()
        AppLog.info("ime create")
        val initialSettings = Settings.load(this)
        enterSendsMessage = initialSettings.enterSendsMessage
        lastConfigKey = UiConfigKey.from(resources.configuration)
        engine = Engine(this, lightweight = initialSettings.rustKeyboard) {
            if (!Settings.load(this).rustKeyboard) {
                composer.onEngineReady()
            }
            cloud.sync()
            cloud.syncVoice()
            contacts.sync()
        }
        contacts = ContactsSync(this, engine) { json, details ->
            rustKeyboard?.setContacts(json, details) ?: -1
        }
        cloud = CloudServices(this, engine) { cloudJson, glossFillJson ->
            rustKeyboard?.syncCloud(cloudJson, glossFillJson)
        }
        composer = Composer(engine, this)
        quickTranslate = QuickTranslate(engine) { currentInputConnection }
        editors = FloatingEditors(this, engine, composer, cloud, quickTranslate, EditorsHost(this))
        voice = VoiceInput(this, engine, VoiceHost(this))
        gestures = KeyboardGestures(composer, voice)
        composer.restoreLanguages(
            Language.of(initialSettings.language, Language.CHINESE),
            Language.of(initialSettings.partner, Language.ENGLISH),
        )
        Settings.preferences(this).registerOnSharedPreferenceChangeListener(settingsListener)
        cloud.start()
        clipboardWatcher.onChanged = {
            panel?.refreshClipboard()
            rustKeyboard?.refreshClipboard()
        }
        verification.start()
        clipboardWatcher.start()
        ClipboardSync.addListener(syncListener)
        ClipboardSync.apply(this)
    }

    override fun onDestroy() {
        AppLog.info("ime destroy")
        rustNotice?.release()
        rustNotice = null
        rustPreview?.hide()
        rustPreview = null
        rustRoot = null
        rustInlineSuggestions?.clear()
        rustInlineSuggestions = null
        rustKeyboard?.destroy()
        rustKeyboard = null
        clipboardWatcher.stop()
        verification.stop()
        contacts.stop()
        ClipboardSync.removeListener(syncListener)
        Settings.preferences(this).unregisterOnSharedPreferenceChangeListener(settingsListener)
        cloud.stop()
        engine.close()
        super.onDestroy()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        @Suppress("DEPRECATION")
        if (level >= TRIM_MEMORY_RUNNING_LOW || level >= TRIM_MEMORY_BACKGROUND) {
            rustKeyboard?.onMemoryWarning()
        }
    }

    override fun onCreateInputView(): View {
        // 键盘重建，开着的语音面板跟着没了
        voice.cancel()
        panel?.clearInlineSuggestions()
        rustNotice?.release()
        rustNotice = null
        rustPreview?.hide()
        rustPreview = null
        rustRoot = null
        rustInlineSuggestions?.clear()
        rustInlineSuggestions = null
        rustKeyboard?.destroy()
        rustKeyboard = null
        val target = game.target()
        AppLog.info("create input view${if (target != null) " (game keyboard)" else ""}")
        val gameSettings = target?.let { GameKeyboard.load(this) }
        val settings = Settings.load(this).let { settings ->
            gameSettings ?: return@let settings
            settings.copy(heightPercent = gameSettings.size.heightPercent, fullscreenAdapt = false)
        }
        if (settings.rustKeyboard) {
            this.panel = null
            cloud.sync(settings)
            return createRustInputView(settings, target, gameSettings)
        }
        return createPanelInputView(settings, target, gameSettings)
    }

    /** 游戏键盘不进横屏的全屏编辑（那会盖住游戏），其余照系统的判断。 */
    override fun onEvaluateFullscreenMode(): Boolean = game.target() == null && super.onEvaluateFullscreenMode()

    override fun onComputeInsets(outInsets: Insets) {
        super.onComputeInsets(outInsets)
        game.computeInsets(outInsets, window.window?.decorView?.height)
    }

    override val editorPackage: String? get() = currentInputEditorInfo?.packageName

    override fun rebuild() {
        closePanel()
        setInputView(onCreateInputView())
        updateFullscreenMode()
    }

    override fun hide() = onHideKeyboard()

    override val gameKeyboard: Boolean? get() = game.enabledHere

    override fun toggleGameKeyboard() = game.toggle()

    /** 深浅色、方向、屏幕、字号、语言或实体键盘变了才重建键盘，见 [UiConfigKey]（#1199）。 */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        handleConfigurationChanged(newConfig)
    }

    override fun onStartInput(attribute: EditorInfo, restarting: Boolean) {
        super.onStartInput(attribute, restarting)
        verification.hide()
        panel?.clearInlineSuggestions()
        rustInlineSuggestions?.clear()
        composer.directInput = attribute.wantsDirectInput()
        composer.plainPunctuation = attribute.wantsPlainPunctuation()
        composer.privateInput = attribute.wantsPrivacy()
        enterLabel = attribute.enterLabel(enterSendsMessage)
        panel?.keyboard?.enterLabel = enterLabel
        cursor.set(attribute.initialSelStart, attribute.initialSelEnd)
        rustKeyboard?.setReturnLabel(enterLabel)
        if (!(restarting && rustKeyboard?.resumeSession() == true)) {
            rustKeyboard?.resetSession()
        }
        rustKeyboard?.setInputContext(
            directInput = attribute.wantsDirectInput(),
            plainPunctuation = attribute.wantsPlainPunctuation(),
            privateInput = attribute.wantsPrivacy(),
            numbers = attribute.wantsNumbers(),
        )
        rustKeyboard?.setHasSelection(cursor.hasSelection)
        rustKeyboard?.setGameKeyboard(game.enabledHere)
        beforeRustBackspace = null
        if (!(restarting && composer.resume())) composer.abandon()
        if (attribute.wantsNumbers()) composer.showNumbers()
    }

    override fun onStartInputView(info: EditorInfo, restarting: Boolean) {
        super.onStartInputView(info, restarting)
        AppLog.info(
            "start input view: ${info.packageName}, inputType 0x${Integer.toHexString(info.inputType)}, " +
                "imeOptions 0x${Integer.toHexString(info.imeOptions)}, restarting $restarting",
        )
        game.rememberLandscapeApp(info.packageName)
        val navStale = panel?.stale() == true ||
            (rustKeyboard != null && rustBottomInset >= 0 && rustBottomInset != currentNavBarInset())
        if (navStale || game.target() != game.packageName) {
            setInputView(onCreateInputView())
            updateFullscreenMode()
        } else {
            rustKeyboard?.setGameKeyboard(game.enabledHere)
        }
        rustKeyboard?.setWindowVisible(true)
        // 网络可能换了（「只在 Wi-Fi 下使用」）
        cloud.sync()
        // 上次读通讯录时系统给了空结果（「仅在使用中允许」时后台读不到），键盘弹出时再读
        contacts.retryIfEmpty()
        clipboardWatcher.capture()
        verification.refresh()
        // 进程可能刚被系统杀过又拉起，或开关刚改过；顺便补一轮
        ClipboardSync.apply(this)
        ClipboardSync.changed()
    }

    /** 系统问「该不该显示键盘」：接着实体键盘时缺省不显示，有时候弹不出来先看这一条。 */
    override fun onEvaluateInputViewShown(): Boolean {
        val shown = super.onEvaluateInputViewShown()
        if (!shown) {
            val config = resources.configuration
            AppLog.warn("input view not shown: keyboard ${config.keyboard}, hardKeyboardHidden ${config.hardKeyboardHidden}")
        }
        return shown
    }

    override fun onWindowShown() {
        super.onWindowShown()
        rustKeyboard?.setWindowVisible(true)
        AppLog.info("window shown")
    }

    override fun onWindowHidden() {
        hideRustTransientOverlays()
        super.onWindowHidden()
        AppLog.info("window hidden")
    }

    override fun onFinishInputView(finishingInput: Boolean) {
        // 先关掉渲染门控与浮层气泡，再重置会话和通知条，避免退回桌面动画期间向 Surface 提交新帧导致闪烁（#1199）
        hideRustTransientOverlays()
        super.onFinishInputView(finishingInput)
        voice.cancel()
        closeEditor()
        rustKeyboard?.closeTopBar(confirmTranslate = true)
        panel?.close()
        verification.hide()
        composer.abandon()
        rustKeyboard?.resetSession()
    }

    override fun onFinishInput() {
        verification.hide()
        panel?.clearInlineSuggestions()
        rustInlineSuggestions?.clear()
        super.onFinishInput()
    }

    override fun onCreateInlineSuggestionsRequest(uiExtras: Bundle): InlineSuggestionsRequest? =
        if (android.os.Build.VERSION.SDK_INT >= 30) InlineSuggestionsHost.request(this, uiExtras) else null

    override fun onInlineSuggestionsResponse(response: InlineSuggestionsResponse): Boolean {
        rustInlineSuggestions?.let {
            it.show(response)
            return true
        }
        val target = panel ?: return false
        target.showInlineSuggestions(response)
        return true
    }

    override fun onUpdateSelection(
        oldSelStart: Int, oldSelEnd: Int,
        newSelStart: Int, newSelEnd: Int,
        candidatesStart: Int, candidatesEnd: Int,
    ) {
        super.onUpdateSelection(
            oldSelStart, oldSelEnd, newSelStart, newSelEnd, candidatesStart, candidatesEnd,
        )
        cursor.update(newSelStart, newSelEnd)
        panel?.refreshEdit()
        rustKeyboard?.setHasSelection(cursor.hasSelection)
        if (editor != null || rustKeyboard?.hasTopBar() == true) return
        val moved = newSelStart != candidatesEnd || newSelEnd != candidatesEnd
        if (candidatesEnd != -1 && moved) {
            composer.onCursorMovedAway()
            rustKeyboard?.onCursorMovedAway()
        }
        if (candidatesEnd == -1 && newSelStart == newSelEnd) {
            val rust = rustKeyboard
            if (rust == null) {
                composer.refreshCompletions()
            } else if (isInputViewShown) {
                val before = currentInputConnection?.getTextBeforeCursor(64, 0)?.toString().orEmpty()
                rust.refreshCompletions(before)
            }
        }
    }

    // 编辑条开着时打的字进编辑条
    override val connection: InputConnection? get() = editor?.connection ?: currentInputConnection

    override var shift: ShiftState
        get() = panel?.keyboard?.shift ?: ShiftState.OFF
        set(value) {
            panel?.keyboard?.shift = value
        }

    override fun sendKey(keyCode: Int) = editor?.onKey(keyCode) ?: sendDownUpKeyEvents(keyCode)

    override fun performEditorAction(): Boolean = dispatchEditorAction(forDedicatedAction = false)

    internal fun performEditorAction(forDedicatedAction: Boolean): Boolean =
        dispatchEditorAction(forDedicatedAction)

    override fun showComposition(preedit: String, candidates: List<Candidate>) {
        shownPreedit = preedit
        shownCandidates = candidates
        panel?.bar?.show(preedit, candidates)
        if (panel?.openPanel == PanelKind.CANDIDATES) {
            // 组句结束（preedit 已空）即自动收起展开面板回到主键盘，即使上屏后联想仍带出了 candidates
            if (preedit.isEmpty() || candidates.isEmpty()) {
                closePanel()
            } else {
                panel?.showCandidates(preedit, candidates, composer.singleChars)
            }
        }
    }

    override fun onExpand() {
        openPanel(PanelKind.CANDIDATES)
        panel?.showCandidates(shownPreedit, shownCandidates, composer.singleChars)
    }

    override fun selectCandidate(index: Int) = composer.select(index)

    override fun toggleSingleChars() = composer.toggleSingleChars()

    override fun clearComposition() = composer.onKey(Key.Clear)

    override fun showKeyboard() {
        rustKeyboard?.setReturnLabel(editor?.enterLabel ?: enterLabel)
        val panel = panel ?: return
        val keyboard = panel.keyboard
        val settings = panel.settings
        keyboard.chinese = composer.chinese
        keyboard.languageLabel = composer.language.key
        keyboard.languageHint = composer.partner.key
        keyboard.languageChoices = Language.entries.map { it.title }
        keyboard.languageChoice = composer.language.ordinal
        keyboard.enterLabel = editor?.enterLabel ?: enterLabel
        val fullWidth = composer.options.fullWidthPunctuation
        // 滑行只给拼音全键盘与英文键盘（常用语编辑条的英文键盘也算）：双拼、五笔、日语的字母不是这样拼词的
        keyboard.swipeLayout = composer.page == Composer.Page.LETTERS && (
            editor?.lettersOnly == true || (!composer.nineKey && !composer.fourteenKey && !composer.zhuyin && !composer.shuangpin && !composer.wubi && !composer.japanese)
        )
        when {
            composer.page == Composer.Page.NUMBERS -> keyboard.setRows(KeyboardLayout.numbers(), side = true)
            composer.page == Composer.Page.SYMBOLS -> keyboard.setRows(KeyboardLayout.symbols(composer.chinese, fullWidth))
            // 常用语的输入码只收字母，九宫格、注音打不出来，换成英文全键盘
            editor?.lettersOnly == true -> keyboard.setRows(KeyboardLayout.qwerty(chinese = false))
            composer.nineKey -> keyboard.setRows(KeyboardLayout.nineKey(), side = true)
            composer.fourteenKey -> keyboard.setRows(KeyboardLayout.fourteenKey(fullWidth))
            composer.zhuyin -> keyboard.setRows(KeyboardLayout.zhuyin(fullWidth))
            composer.shuangpin -> keyboard.setRows(
                KeyboardLayout.shuangpin(
                    Shuangpin.keycaps(composer.shuangpinScheme), composer.shuangpinScheme, fullWidth,
                    hints = settings.shuangpinHints,
                ),
            )
            else -> keyboard.setRows(KeyboardLayout.qwerty(composer.chinese, composer.japanese, fullWidth))
        }
        showSideItems(emptyList())
    }

    /** 左列：数字键盘上是符号，九宫格组句中是同码拼音，平时是标点。 */
    override fun showSideItems(pinyinChoices: List<String>) {
        panel?.keyboard?.setSideItems(
            when {
                composer.page == Composer.Page.NUMBERS -> KeyboardLayout.NUMBER_SIDE
                else -> pinyinChoices.ifEmpty { KeyboardLayout.sidePunctuation(composer.options.fullWidthPunctuation) }
            },
        )
    }

    /** 语言换了：记进设置（自己写的不重建键盘），中英键跟着重画。 */
    override fun onLanguageChanged() {
        writeSettings {
            Settings.preferences(this).edit()
                .putString(Settings.KEY_LANGUAGE, composer.language.name)
                .putString(Settings.KEY_PARTNER, composer.partner.name)
                .commit()
        }
        showKeyboard()
    }

    override fun onSelect(index: Int) = composer.select(index)

    override fun onMoveCaret(index: Int) = composer.moveCaret(index)

    override fun onSelectTranslation(index: Int, sense: Int) = composer.selectTranslation(index, sense)

    override fun onForget(index: Int) = composer.forget(index)

    override fun showNotice(text: String) = toast(text)

    override fun openSymbolPanel() = openPanel(PanelKind.SYMBOLS)

    override fun onToolbar(tool: ToolbarTool) = when (tool) {
        ToolbarTool.EMOJI -> openPanel(PanelKind.EMOJI)
        ToolbarTool.KEYBOARDS -> openPanel(PanelKind.KEYBOARDS)
        ToolbarTool.VOICE -> voiceInput()
        ToolbarTool.SYMBOLS -> openPanel(PanelKind.SYMBOLS)
        ToolbarTool.CLIPBOARD -> clipboard()
        ToolbarTool.TRANSLATE -> toggleTranslate()
        ToolbarTool.RESIZE -> startResize()
        ToolbarTool.PHRASES -> openPanel(PanelKind.PHRASES)
        ToolbarTool.SWITCH_INPUT_METHOD -> switchInputMethod()
        ToolbarTool.SETTINGS -> openSettings()
        ToolbarTool.EDIT -> openPanel(PanelKind.EDIT)
    }

    override fun openFunctions() = openPanel(PanelKind.FUNCTIONS)

    override fun openPanel(kind: PanelKind) {
        rustKeyboard?.let { rust ->
            when (kind) {
                PanelKind.CLIPBOARD -> rust.openClipboardPanel(phrasesFirst = false)
                PanelKind.PHRASES -> rust.openClipboardPanel(phrasesFirst = true)
                else -> Unit
            }
            return
        }
        panel?.open(kind)
    }

    override fun closePanel() {
        // 返回键关的是语音面板：这一段不要了
        if (voice.active) {
            voice.cancel()
            return
        }
        if (hideRustImagePreview()) return
        val rust = rustKeyboard
        if (rust != null) {
            rust.closePanel()
            return
        }
        val candidates = panel?.openPanel == PanelKind.CANDIDATES
        panel?.close()
        // 单字是展开面板里的筛选：收起就回到全部候选
        if (candidates && composer.singleChars) composer.toggleSingleChars()
    }

    override fun commitText(text: String) = composer.commitPanelText(text)

    override fun commitSymbol(text: String) = composer.commitPanelSymbol(text)

    override fun deleteBackward() = composer.onKey(Key.Backspace)

    /** 编辑板的四个方向键（连选、到开头结尾）在 [CursorMover] 里，这里只把当前输入框递过去。 */
    override fun moveCursor(move: CursorMove, selecting: Boolean) = cursor.move(connection, move, selecting)

    override fun editText(id: Int) = cursor.editText(connection, id)

    override val hasSelection: Boolean get() = cursor.hasSelection

    override fun startResize() {
        closePanel()
        panel?.bar?.startResize()
    }

    override fun switchInputMethod() {
        getSystemService(InputMethodManager::class.java).showInputMethodPicker()
    }

    override fun chooseLayout(layout: Settings.Layout) {
        closePanel()
        composer.chooseLanguage(Language.CHINESE)
        Settings.preferences(this).edit().putString(Settings.KEY_LAYOUT, layout.name).apply()
    }

    override fun chooseEnglish() {
        closePanel()
        composer.chooseLanguage(Language.ENGLISH)
    }

    override fun chooseJapanese() {
        closePanel()
        composer.chooseLanguage(Language.JAPANESE)
    }

    override val english: Boolean get() = !composer.chinese && !composer.japanese

    override val japanese: Boolean get() = composer.japanese

    override fun setToggle(key: String, on: Boolean) {
        reopenPanel = panel?.openPanel
        Settings.preferences(this).edit().putBoolean(key, on).apply()
    }

    override fun setChoice(key: String, value: String) {
        reopenPanel = panel?.openPanel
        Settings.preferences(this).edit().putString(key, value).apply()
    }

    /** 面板开着时系统返回键先关面板。 */
    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        val hasPanel = panel?.openPanel != null || voice.active ||
            rustPreview?.visible == true ||
            rustKeyboard?.hasOpenPanel() == true
        if (keyCode == KeyEvent.KEYCODE_BACK && event.repeatCount == 0 && hasPanel) {
            closePanel()
            backConsumed = true
            return true
        }
        return super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode == KeyEvent.KEYCODE_BACK && backConsumed) {
            backConsumed = false
            return true
        }
        return super.onKeyUp(keyCode, event)
    }

    override fun openSettings() {
        startActivity(
            Intent(this, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP),
        )
    }

    private fun onHideKeyboard() = requestHideSelf(0)

    internal fun onBottomAction(action: BottomAction) = when (action) {
        BottomAction.SWITCH_INPUT_METHOD -> switchInputMethod()
        BottomAction.VOICE -> voiceInput()
        BottomAction.CLIPBOARD -> clipboard()
        BottomAction.HIDE_KEYBOARD -> onHideKeyboard()
        BottomAction.NONE -> Unit
    }

    /** 工具栏、全面屏底栏的剪贴板：打开剪贴板面板。 */
    private fun clipboard() {
        rustKeyboard?.let {
            it.openClipboardPanel(phrasesFirst = false)
            return
        }
        openPanel(PanelKind.CLIPBOARD)
    }

    internal fun currentNavBarInset(): Int = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
        getSystemService(WindowManager::class.java).currentWindowMetrics.windowInsets
            .getInsetsIgnoringVisibility(WindowInsets.Type.navigationBars()).bottom
    } else {
        val id = resources.getIdentifier("navigation_bar_height", "dimen", "android")
        if (id > 0) resources.getDimensionPixelSize(id) else 0
    }

    override val clipboardLimit: Int get() = Settings.load(this).clipboardLimit

    override fun openPieces(text: String) {
        panel?.open(PanelKind.PIECES, text)
    }

    override fun textPieces(text: String): List<String> = engine.textPieces(text)

    override fun phrasesChanged() {
        engine.reloadPhrases(ClipboardStore.userDir(this))
        rustKeyboard?.reloadPhrases()
    }

    override fun toast(message: String) = Toast.makeText(this, message, Toast.LENGTH_SHORT).show()

    /**
     * 要先配好才能用的功能（语音、快捷翻译）：在工具栏的位置放一句提示，点它打开 [page]；
     * 不只弹 toast：toast 一闪就过，也没有去设置的路。键盘没建起来时退回 toast。
     */
    internal fun needsSetup(message: String, page: Class<*>) {
        val notice = rustNotice
        if (rustKeyboard != null && notice != null) {
            closePanel()
            notice.show(message) {
                startActivity(Intent(this, page).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
            return
        }
        val bar = panel?.bar ?: return toast(message)
        closePanel()
        bar.showNotice(message) {
            startActivity(Intent(this, page).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    private fun showRustNotice(message: String) {
        if (message.isEmpty()) return
        rustNotice?.show(message) ?: toast(message)
    }

    override fun composeText(text: String) {
        currentInputConnection?.setComposingText(text, 1)
    }

    override fun finishComposeText() {
        currentInputConnection?.finishComposingText()
    }

    override fun copyToClipboard(text: String) {
        getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("青简", text))
        toast("已复制")
    }

    override fun commitImage(path: String) = commitClipboardImage(path)

    override fun saveImage(path: String) = saveClipboardImage(path)

    override fun editPhrase(phrase: PhraseItem?, group: String) = editors.editPhrase(phrase, group)

    override fun editClip(index: Int, text: String) = editors.editClip(index, text)

    internal fun toggleTranslate() = editors.toggleTranslate()

    private fun closeEditor() {
        if (::editors.isInitialized) editors.close()
    }

    /** 工具栏的话筒、全面屏底栏的语音键：点一下开始说，说完点「完成」。 */
    private fun voiceInput() {
        voice.start(holding = false)
    }

    override fun hideKeyboard() = onHideKeyboard()

    override fun onResizeDrag(deltaPx: Float, done: Boolean) {
        val keyboard = panel?.keyboard ?: return
        val from = resizeFrom ?: Settings.load(this).heightPercent.also { resizeFrom = it }
        val percent = (from + deltaPx / keyboard.baseHeight * 100).toInt()
            .coerceIn(Settings.HEIGHT_MIN, Settings.HEIGHT_MAX)
        keyboard.setHeightPercent(percent)
        if (done) {
            resizeFrom = null
            writeSettings { Settings.preferences(this).edit().putInt(Settings.KEY_HEIGHT, percent).commit() }
        }
    }

    internal companion object {
        const val MAX_RUST_CLEAR = 5000
        const val MAX_RUST_LINE = 4000
        const val MAX_RUST_WORD = 200
    }
}
