package app.qingjian.inputmethod.keyboard

import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.PREDICTION_POLL_MS
import app.qingjian.inputmethod.keyboard.RustKeyboardView.PendingInputContext
import app.qingjian.inputmethod.panel.VoicePanel
import app.qingjian.inputmethod.panel.VoiceSurface

// 输入法服务对自绘键盘的操作：会话落定与重置、输入框状态、面板、剪贴板与常用语、删除手势、语音、云联想与补全。

/** 收尾当前组句（如语音启动前提交拼音原始串 / 注音首候选），并同步清掉内联组句态。 */
fun RustKeyboardView.settleSession() {
    cancelTick()
    stopPredictionPolling()
    choicePopupOverlay.dismiss()
    val h = handle
    if (destroyed || h == 0L) return
    val hasCommands = Native.mobileSettle(h)
    if (composingLost && (hasCommands || lastComposingPreedit.isNotEmpty())) {
        composingLost = false
        val versions = ArrayList<String>(sentPreedits.size + 1)
        versions.addAll(sentPreedits)
        if (lastComposingPreedit.isNotEmpty()) versions.add(lastComposingPreedit)
        if (versions.isNotEmpty()) host.onDropStalePreedit(versions)
    }
    val committed = if (hasCommands) drainCommands() else false
    val currentPreedit = Native.mobilePreedit(h).orEmpty()
    syncComposingText(currentPreedit, committed)
    renderDirty()
    notifyStripStateIfChanged(h)
}

/** 输入框切换或键盘收起时重置组句与手势状态并落盘学习数据。 */
fun RustKeyboardView.resetSession() {
    cancelTick()
    stopPredictionPolling()
    choicePopupOverlay.dismiss()
    lastComposingPreedit = ""
    sentPreedits.clear()
    composingLost = false
    activeTouchPointers = 0
    host.onTranslateCancel()
    val h = handle
    if (h != 0L) {
        Native.mobileReset(h)
        applyExtraTopHeight(0f)
        renderDirty()
        notifyStripStateIfChanged(h)
    } else {
        applyExtraTopHeight(0f)
    }
}

/** 同一个输入框触发 `restartInput` 时尽量保住正在进行的手势、组句或联想/撤销条。 */
fun RustKeyboardView.resumeSession(): Boolean {
    if (activeTouchPointers > 0) {
        if (lastComposingPreedit.isNotEmpty()) composingLost = true
        return true
    }
    if (lastComposingPreedit.isNotEmpty()) {
        composingLost = true
        return true
    }
    return !acceptsInlineSuggestions()
}

/** 组句期间用户点到输入框其他位置：收尾当前组句（不留分词撇号，注音提交首候选）。 */
fun RustKeyboardView.onCursorMovedAway() {
    if (activeTouchPointers > 0) return
    if (lastComposingPreedit.isNotEmpty()) {
        settleSession()
    }
}

/** 同步输入框类型上下文（密码/邮箱直通、网址半角标点、无痕隐私、数字框自动切数字页）。 */
fun RustKeyboardView.setInputContext(
    directInput: Boolean,
    plainPunctuation: Boolean,
    privateInput: Boolean,
    numbers: Boolean,
) {
    pendingInputContext = PendingInputContext(directInput, plainPunctuation, privateInput, numbers)
    val h = handle
    if (!destroyed && h != 0L) {
        Native.mobileSetInputContext(h, directInput, plainPunctuation, privateInput, numbers)
        renderDirty()
        notifyStripStateIfChanged(h)
    }
}

/** 同步输入框是否有选区（编辑板复制/剪切高亮或置灰）。 */
fun RustKeyboardView.setHasSelection(hasSelection: Boolean) {
    pendingHasSelection = hasSelection
    val h = handle
    if (!destroyed && h != 0L && Native.mobileSetHasSelection(h, hasSelection)) {
        renderDirty()
    }
}

/** 同步当前应用的游戏键盘功能面板入口状态（null 隐藏，false 未开，true 已开）。 */
fun RustKeyboardView.setGameKeyboard(enabled: Boolean?) {
    val encoded = when (enabled) {
        null -> -1
        false -> 0
        true -> 1
    }
    pendingGameKeyboard = encoded
    val h = handle
    if (!destroyed && h != 0L) {
        Native.mobileSetGameKeyboard(h, encoded)
        renderDirty()
    }
}

/** 悬浮游戏键盘等场景临时抑制分离键盘（不改用户持久化设置）。 */
fun RustKeyboardView.setSplitSuppressed(suppressed: Boolean) {
    pendingSplitSuppressed = suppressed
    val h = handle
    if (!destroyed && h != 0L) {
        Native.mobileSetSplitSuppressed(h, suppressed)
        renderDirty()
    }
}

/** 宿主系统自动填充 / 验证码浮条显示时让出工具栏中间区。 */
fun RustKeyboardView.setToolsReplaced(replaced: Boolean) {
    pendingToolsReplaced = replaced
    val h = handle
    if (!destroyed && h != 0L && Native.mobileSetToolsReplaced(h, replaced)) {
        renderDirty()
    }
}

/** 当前是否处于可承载系统自动填充 / 验证码浮条的空闲工具栏态。 */
fun RustKeyboardView.acceptsInlineSuggestions(): Boolean {
    val h = handle
    if (destroyed || h == 0L) return true
    return Native.mobileAcceptsInlineSuggestions(h)
}

/** 当前是否有覆盖面板或顶部浮条处于打开状态（供系统返回键优先关闭）。 */
fun RustKeyboardView.hasOpenPanel(): Boolean {
    val h = handle
    return !destroyed && h != 0L && (Native.mobileHasOpenPanel(h) || Native.mobileHasTopBar(h))
}

/** 当前是否打开了 Rust 自绘顶部浮条（常用语编辑条 / 快捷翻译条）。 */
fun RustKeyboardView.hasTopBar(): Boolean {
    val h = handle
    return !destroyed && h != 0L && Native.mobileHasTopBar(h)
}

/** 关闭当前覆盖面板（若无覆盖面板但开着顶部浮条则收起顶部浮条）；返回是否确实关闭。 */
fun RustKeyboardView.closePanel(): Boolean {
    val h = handle
    if (destroyed || h == 0L) return false
    val closed = Native.mobileClosePanel(h)
    if (closed) {
        choicePopupOverlay.dismiss()
        syncComposingText(Native.mobilePreedit(h).orEmpty(), committed = false)
        renderDirty()
        notifyStripStateIfChanged(h)
        return true
    }
    if (Native.mobileHasTopBar(h)) {
        closeTopBar(confirmTranslate = true)
        return true
    }
    return false
}

/** 打开 Rust 自绘快捷翻译条。 */
fun RustKeyboardView.openTranslateBar(source: String, target: String) {
    val h = handle
    if (destroyed || h == 0L) return
    choicePopupOverlay.dismiss()
    val hasCommands = Native.mobileOpenTranslateBar(h, source, target)
    val committed = if (hasCommands) drainCommands() else false
    syncComposingText(Native.mobilePreedit(h).orEmpty(), committed)
    renderDirty()
    notifyStripStateIfChanged(h)
}

/** 关闭 Rust 自绘顶部浮条；`confirmTranslate` 为 true 时若翻译条有译文则一并提交。 */
fun RustKeyboardView.closeTopBar(confirmTranslate: Boolean = false) {
    val h = handle
    if (destroyed || h == 0L || !Native.mobileHasTopBar(h)) return
    choicePopupOverlay.dismiss()
    val hasCommands = Native.mobileCloseTopBar(h, confirmTranslate)
    val committed = if (hasCommands) drainCommands() else false
    syncComposingText(Native.mobilePreedit(h).orEmpty(), committed)
    renderDirty()
    notifyStripStateIfChanged(h)
}

/** 回传快捷翻译成功结果到 Rust 顶部浮条并同步实时译文预览。 */
fun RustKeyboardView.setTranslateResult(seq: Long, translated: String) {
    val h = handle
    if (destroyed || h == 0L) return
    if (Native.mobileSetTranslateResult(h, seq, translated)) {
        syncComposingText(Native.mobilePreedit(h).orEmpty(), committed = false)
        renderDirty()
    }
}

/** 回传快捷翻译失败原因到 Rust 顶部浮条。 */
fun RustKeyboardView.setTranslateError(seq: Long, message: String) {
    val h = handle
    if (destroyed || h == 0L) return
    if (Native.mobileSetTranslateError(h, seq, message)) {
        renderDirty()
    }
}

internal fun RustKeyboardView.applyExtraTopHeight(heightDp: Float) {
    val clamped = heightDp.coerceAtLeast(0f)
    if (kotlin.math.abs(extraTopHeightDp - clamped) <= 0.5f) return
    extraTopHeightDp = clamped
    choicePopupOverlay.dismiss()
    requestLayout()
}

/** 打开剪贴板或常用语面板（供全面屏底栏、浮层编辑返回等宿主入口调用）。 */
fun RustKeyboardView.openClipboardPanel(phrasesFirst: Boolean) {
    val h = handle
    if (!destroyed && h != 0L) {
        choicePopupOverlay.dismiss()
        Native.mobileOpenClipboardPanel(h, phrasesFirst)
        renderDirty()
        notifyStripStateIfChanged(h)
    }
}

internal fun RustKeyboardView.notifyStripStateIfChanged(h: Long) {
    val accepts = Native.mobileAcceptsInlineSuggestions(h)
    val notice = Native.mobileHasNotice(h)
    if (accepts != lastAcceptsSuggestions || notice != lastHasNotice) {
        lastAcceptsSuggestions = accepts
        lastHasNotice = notice
        onStripStateChanged?.invoke()
    }
}

/** 响应系统 `onTrimMemory`，清空底图与文字缓存并落盘学习数据。 */
fun RustKeyboardView.onMemoryWarning() {
    val h = handle
    if (h != 0L) {
        Native.mobileMemoryWarning(h)
    }
}

/** 在候选条区域展示一条 Rust 自绘轻提示；`actionId` 非空时点它经 `Host.onNoticeAction` 回调。 */
fun RustKeyboardView.showNotice(
    message: String,
    actionId: String = "",
    durationMs: Long = 5000L,
) {
    val h = handle
    if (destroyed || h == 0L) return
    val nextTick = Native.mobileShowNotice(
        h,
        message,
        actionId,
        durationMs,
        android.os.SystemClock.uptimeMillis(),
    )
    renderDirty()
    onStripStateChanged?.invoke()
    if (nextTick > 0L) scheduleTick(nextTick)
}

/** 收起顶部轻提示条。 */
fun RustKeyboardView.hideNotice() {
    val h = handle
    if (destroyed || h == 0L) return
    if (Native.mobileHideNotice(h)) {
        renderDirty()
        onStripStateChanged?.invoke()
    }
}

/** 当前是否正展示顶部轻提示条。 */
fun RustKeyboardView.hasNotice(): Boolean {
    val h = handle
    return !destroyed && h != 0L && Native.mobileHasNotice(h)
}

/** 关闭全屏剪贴板图片预览；若此前开着返回 true。 */
fun RustKeyboardView.closeImagePreview(): Boolean {
    val h = handle
    if (destroyed || h == 0L) return false
    if (Native.mobileCloseImagePreview(h)) {
        renderDirty()
        return true
    }
    return false
}

/** 当前是否正展示全屏剪贴板图片预览。 */
fun RustKeyboardView.hasImagePreview(): Boolean {
    val h = handle
    return !destroyed && h != 0L && Native.mobileHasImagePreview(h)
}

/** 驱动 Rust 自绘局域网同步边缘霓虹灯（颜色与节奏与桌面 / iOS 一致）。 */
fun RustKeyboardView.triggerSyncNeon(phase: String, speedBytesPerSec: Long = 0L) {
    val h = handle
    if (destroyed || h == 0L) return
    // 键盘没显示时不亮灯，否则定时器会一直空转到这次同步结束
    if (!windowVisible && phase != "stop") return
    val animated = android.provider.Settings.Global.getFloat(
        context.contentResolver,
        android.provider.Settings.Global.ANIMATOR_DURATION_SCALE,
        1f,
    ) > 0f
    val nextTick = Native.mobileTriggerSyncNeon(
        h,
        phase,
        speedBytesPerSec,
        animated,
        android.os.SystemClock.uptimeMillis(),
    )
    renderDirty()
    if (nextTick > 0L) scheduleTick(nextTick)
}

/** 剪贴板监听记入新条目或跨设备同步完成时刷新剪贴板面板。 */
fun RustKeyboardView.refreshClipboard() {
    val h = handle
    if (!destroyed && h != 0L && Native.mobileRefreshClipboard(h)) {
        renderDirty()
    }
}

/** 常用语增改后重载输入码并刷新常用语面板。 */
fun RustKeyboardView.reloadPhrases() {
    val h = handle
    if (!destroyed && h != 0L && Native.mobileReloadPhrases(h)) {
        renderDirty()
    }
}

/** 同步通讯录联系人 JSON 到 Rust 引擎；句柄尚未就绪时暂存，就绪后自动补交。 */
fun RustKeyboardView.setContacts(json: String, details: Boolean): Int {
    pendingContactsJson = json
    pendingContactDetails = details
    val h = handle
    if (destroyed || h == 0L) return -1
    return Native.mobileSetContacts(h, json, details)
}

/** 语音识别结果经 Rust 引擎上屏（转繁体并记统计与历史），返回最终文本。 */
fun RustKeyboardView.commitVoice(text: String): String {
    val h = handle
    if (destroyed || h == 0L) return text
    val committed = Native.mobileCommitVoice(h, text) ?: text
    renderDirty()
    notifyStripStateIfChanged(h)
    return committed
}

/** 同步云联想与释义兜底配置 JSON 到 Rust 引擎；句柄未就绪时暂存。 */
fun RustKeyboardView.syncCloud(cloudJson: String?, glossFillJson: String?) {
    pendingCloudJson = cloudJson
    pendingGlossFillJson = glossFillJson
    val h = handle
    if (!destroyed && h != 0L) {
        Native.mobileSetCloud(h, cloudJson)
        Native.mobileSetGlossFill(h, glossFillJson)
    }
}

/** 工具框打开时关闭输入统计与云联想，关闭后恢复。 */
fun RustKeyboardView.setMetered(metered: Boolean) {
    pendingMetered = metered
    val h = handle
    if (!destroyed && h != 0L) {
        Native.mobileSetMetered(h, metered)
        if (!metered) stopPredictionPolling()
    }
}

/** 删除键上滑清空光标前文字后，在候选条放一个「撤销」按钮。 */
fun RustKeyboardView.offerUndoClear(text: String) {
    val h = handle
    if (!destroyed && h != 0L && text.isNotEmpty()) {
        Native.mobileOfferUndoClear(h, text)
        renderDirty()
        notifyStripStateIfChanged(h)
    }
}

/** 同步删除键按下前快照的光标前正文到 Rust 会话。 */
fun RustKeyboardView.setBeforeBackspace(text: String?) {
    val h = handle
    if (!destroyed && h != 0L) {
        Native.mobileSetBeforeBackspace(h, text)
    }
}

/** 删除键下滑删整行：算还需从输入框删除的后缀并挂「撤销」。 */
fun RustKeyboardView.applyDeleteLine(remaining: String): String {
    val h = handle
    if (destroyed || h == 0L) return ""
    val toDelete = Native.mobileApplyDeleteLine(h, remaining).orEmpty()
    renderDirty()
    notifyStripStateIfChanged(h)
    return toDelete
}

/** 删除键快速左划删一词：算还需从输入框删除的后缀并挂「撤销」。 */
fun RustKeyboardView.applyDeleteWord(remaining: String): String {
    val h = handle
    if (destroyed || h == 0L) return ""
    val toDelete = Native.mobileApplyDeleteWord(h, remaining).orEmpty()
    renderDirty()
    notifyStripStateIfChanged(h)
    return toDelete
}

/** 删除键左拖在非组句态删一格：返回 null 表示删不动停循环，否则删除返回后缀。 */
fun RustKeyboardView.applyDeleteDragStep(remaining: String): String? {
    val h = handle
    if (destroyed || h == 0L) return null
    return Native.mobileApplyDeleteDragStep(h, remaining)
}

/** 删除键左拖在非组句态松手结算：净删除挂「撤销」并按需重绘候选条。 */
fun RustKeyboardView.finishDeleteDrag(nowBeforeCursor: String) {
    val h = handle
    if (!destroyed && h != 0L && Native.mobileFinishDeleteDrag(h, nowBeforeCursor)) {
        renderDirty()
        notifyStripStateIfChanged(h)
    }
}

/** 非组句态按光标前文字刷新邮箱后缀或算式结果补全。 */
fun RustKeyboardView.refreshCompletions(beforeCursor: String) {
    val h = handle
    if (!destroyed && h != 0L && Native.mobileComplete(h, beforeCursor)) {
        renderDirty()
        notifyStripStateIfChanged(h)
    }
}

/** 常用语编辑「输入码」直通英文全键盘临时覆盖。 */
fun RustKeyboardView.setCodeInputMode(enabled: Boolean) {
    pendingCodeInputMode = enabled
    val h = handle
    if (!destroyed && h != 0L) {
        Native.mobileSetCodeInputMode(h, enabled)
        renderDirty()
    }
}

internal fun RustKeyboardView.updatePredictionPolling(h: Long) {
    if (Native.mobilePredictionActive(h)) {
        if (!surroundingSent) {
            surroundingSent = true
            host.onRequestSurrounding()?.let { (before, after) ->
                Native.mobileSetSurrounding(h, before, after)
            }
        }
        if (!predictionPolling) {
            predictionPolling = true
            mainHandler.postDelayed(predictionPollRunnable, PREDICTION_POLL_MS)
        }
    } else {
        stopPredictionPolling()
    }
}

internal fun RustKeyboardView.stopPredictionPolling() {
    predictionPolling = false
    surroundingSent = false
    mainHandler.removeCallbacks(predictionPollRunnable)
}

/** 打开 Rust 全自绘语音面板，返回 `VoicePanel.Surface` 供 `VoiceInput` 推送音量波形与识别状态。 */
fun RustKeyboardView.openVoiceSurface(
    actions: VoicePanel.Actions,
    holding: Boolean,
    actionLabel: String,
): VoiceSurface? {
    val h = handle
    if (destroyed || h == 0L) return null
    choicePopupOverlay.dismiss()
    voiceActions = actions
    Native.mobileOpenVoicePanel(h, holding, actionLabel)
    renderDirty()
    return object : VoiceSurface {
        override var holding: Boolean = holding
        override var recognizing: Boolean = false
            set(value) {
                field = value
                val cur = handle
                if (!destroyed && cur != 0L && Native.mobileSetVoiceRecognizing(cur, value)) {
                    renderDirty()
                }
            }
        override val target: VoicePanel.Target = VoicePanel.Target.NONE
        override fun addLevel(level: Float) {
            val cur = handle
            if (!destroyed && cur != 0L && Native.mobilePushVoiceLevel(cur, level)) {
                renderDirty()
            }
        }
        override fun track(screenX: Float, screenY: Float) {
            // 按住空格滑动选区已由 Rust `MobileKeyboard` 直接处理
        }
    }
}

/** 关闭 Rust 全自绘语音面板。 */
fun RustKeyboardView.closeVoiceSurface() {
    voiceActions = null
    val h = handle
    if (!destroyed && h != 0L) {
        Native.mobileCloseVoicePanel(h)
        renderDirty()
    }
}

/** 打开功能面板（`tab < 0` 恢复上次页签，`0` 常用功能、`1` 键盘设置）。 */
fun RustKeyboardView.openFunctionsPanel(tab: Int = -1) {
    pendingOpenFunctionsTab = tab
    val h = handle
    if (!destroyed && h != 0L) {
        pendingOpenFunctionsTab = null
        choicePopupOverlay.dismiss()
        Native.mobileOpenFunctionsPanel(h, tab)
        renderDirty()
        notifyStripStateIfChanged(h)
    }
}
