package app.qingjian.inputmethod.keyboard

import app.qingjian.inputmethod.core.AppLog
import app.qingjian.inputmethod.core.BundledData
import app.qingjian.inputmethod.core.Native
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.FLAG_HAPTIC
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.FLAG_HAPTIC_HOLD
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.FLAG_HAS_COMMANDS
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.FLAG_NEEDS_RENDER
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.MAX_SENT_PREEDITS
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.MODE_FOURTEEN_KEY
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.MODE_NINE_KEY
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.MODE_QWERTY
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.MODE_SHUANGPIN
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.MODE_WUBI
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.MODE_ZHUYIN
import app.qingjian.inputmethod.keyboard.RustKeyboardView.Companion.MODE_STROKE
import app.qingjian.inputmethod.settings.Settings
import java.io.File
import kotlin.concurrent.thread

// Rust 句柄的装配与命令执行：异步创建、把设置推给句柄、处理触摸结果、上屏与组句文字、执行命令队列。

internal fun RustKeyboardView.createAsync(widthPt: Float, heightPt: Float) {
    val loading = ++generation
    val app = context.applicationContext
    val initialSettings = settings
    val initialDark = dark
    val fullWidth = initialSettings.inputOptions.fullWidthPunctuation
    val heightPercent = initialSettings.heightPercent
    val initialMode = layoutToMode(initialSettings.layout)
    thread(name = "qingjian-mobile-init") {
        val dataDir = BundledData.ensure(app)
        val userDir = File(app.filesDir, "user").apply { mkdirs() }
        val created = Native.mobileCreate(
            dataDir.path,
            userDir.path,
            widthPt,
            heightPt,
            density,
            fullWidth,
            heightPercent,
            initialDark,
            MODE_QWERTY,
        )
        if (created != 0L) {
            applySettingsToHandle(created, initialSettings, initialDark)
            if (initialMode != MODE_QWERTY) {
                Native.mobileSetMode(created, initialMode)
            }
        }
        mainHandler.post {
            if (destroyed || loading != generation || created == 0L) {
                if (created != 0L) Native.mobileDestroy(created)
                if (created == 0L) AppLog.error("RustKeyboardView mobileCreate failed")
                return@post
            }
            handle = created
            if (settings != initialSettings || dark != initialDark) {
                applySettingsToHandle(created, settings, dark)
                if (settings.layout != initialSettings.layout) {
                    Native.mobileSetMode(created, layoutToMode(settings.layout))
                }
            }
            Native.mobileSetNativeChoicePopup(created, true)
            Native.mobileSetReturnLabel(created, returnLabel)
            pendingContactsJson?.let { Native.mobileSetContacts(created, it, pendingContactDetails) }
            pendingInputContext?.let { ctx ->
                Native.mobileSetInputContext(
                    created,
                    ctx.directInput,
                    ctx.plainPunctuation,
                    ctx.privateInput,
                    ctx.numbers,
                )
            }
            Native.mobileSetHasSelection(created, pendingHasSelection)
            Native.mobileSetGameKeyboard(created, pendingGameKeyboard)
            Native.mobileSetSplitSuppressed(created, pendingSplitSuppressed)
            Native.mobileSetToolsReplaced(created, pendingToolsReplaced)
            Native.mobileSetCloud(created, pendingCloudJson)
            Native.mobileSetGlossFill(created, pendingGlossFillJson)
            Native.mobileSetMetered(created, pendingMetered)
            if (pendingCodeInputMode) {
                Native.mobileSetCodeInputMode(created, true)
            }
            pendingOpenFunctionsTab?.let { tab ->
                pendingOpenFunctionsTab = null
                Native.mobileOpenFunctionsPanel(created, tab)
            }
            val kbH = height - hudOffsetPx
            if (width > 0 && kbH > 0) {
                Native.mobileResize(
                    created,
                    width / density,
                    kbH / density,
                    density,
                    settings.inputOptions.fullWidthPunctuation,
                    settings.heightPercent,
                )
            }
            ensureSurface(created)
            renderDirty()
            notifyStripStateIfChanged(created)
        }
    }
}

internal fun RustKeyboardView.layoutToMode(layout: Settings.Layout): Int = when (layout) {
    Settings.Layout.QWERTY -> MODE_QWERTY
    Settings.Layout.NINE_KEY -> MODE_NINE_KEY
    Settings.Layout.FOURTEEN_KEY -> MODE_FOURTEEN_KEY
    Settings.Layout.SHUANGPIN -> MODE_SHUANGPIN
    Settings.Layout.WUBI -> MODE_WUBI
    Settings.Layout.ZHUYIN -> MODE_ZHUYIN
    Settings.Layout.STROKE -> MODE_STROKE
}

internal fun RustKeyboardView.applySettingsToHandle(h: Long, current: Settings, currentDark: Boolean) {
    Native.mobileSetOptions(h, current.inputOptions.toJson())
    Native.mobileSetShuangpin(
        h,
        current.shuangpinScheme,
        current.shuangpinRawPreedit,
        current.shuangpinHints,
    )
    Native.mobileSetCodeScheme(h, current.codeScheme, current.wubiMixed, current.wubiClearOnEmpty)
    Native.mobileSetEnglishCandidates(h, current.englishCandidates)
    Native.mobileSetGestureConfig(
        h,
        current.flickSymbols,
        current.flickClear,
        current.spaceCursor,
        current.swipeInput,
    )
    Native.mobileSetDeleteGestures(
        h,
        current.flickDeleteLine,
        current.flickDeleteWord,
        current.flickDeleteByCharChinese,
        current.flickDeleteByCharEnglish,
    )
    Native.mobileSetFlickDownEdit(h, current.flickDownEdit)
    Native.mobileSetLayoutPrefs(
        h,
        current.arrangement.ordinal,
        current.longPressUpper,
    )
    Native.mobileSetShowPeriodKey(h, current.showPeriodKey)
    Native.mobileSetSplitConfig(
        h,
        current.splitMode.ordinal,
        current.splitDuplicateKeys,
        Settings.splitGapPercent(current.splitGapPosition),
    )
    Native.mobileSetLanguage(
        h,
        current.language ?: "CHINESE",
        current.partner ?: "ENGLISH",
        current.keepChinese,
    )
    Native.mobileSetAppearance(h, current.theme, currentDark)
    Native.mobileSetTextScales(h, current.textSize.scale, current.keyTextSize.scale)
    Native.mobileSetClipboardLimit(h, current.clipboardLimit)
    Native.mobileSetCodeHighlight(h, current.codeHighlight)
    Native.mobileSetTraditional(h, current.traditional)
    Native.mobileSetToolbar(h, current.toolbarCsv)
    Native.mobileSetSymbolPrefs(
        h,
        current.nineKeyPunct,
        current.commonSymbols,
        current.pinCommonSymbols,
    )
    Native.mobileSetQuickToggles(
        h,
        current.haptic,
        current.keyPopup,
        current.fullscreenAdapt,
        current.keepChinese,
    )
    Native.mobileSetVoiceHoldSpace(h, current.voiceHoldSpace)
}

internal fun RustKeyboardView.handleOutcome(packed: Long) {
    val haptic = (packed and FLAG_HAPTIC) != 0L
    val hapticHold = (packed and FLAG_HAPTIC_HOLD) != 0L
    val needsRender = (packed and FLAG_NEEDS_RENDER) != 0L
    val hasCommands = (packed and FLAG_HAS_COMMANDS) != 0L
    val nextTickMs = (packed ushr 32) and 0xFFFF_FFFFL
    applyOutcome(haptic, hapticHold, needsRender, hasCommands, nextTickMs)
}

internal fun RustKeyboardView.applyOutcome(
    haptic: Boolean,
    hapticHold: Boolean,
    needsRender: Boolean,
    hasCommands: Boolean,
    nextTickMs: Long,
) {
    if (hapticHold) {
        Haptics.hold(context)
    } else if (haptic) {
        Haptics.tap(context)
    }
    val h = handle
    val preeditBefore = if (!destroyed && h != 0L) Native.mobilePreedit(h).orEmpty() else ""
    if (composingLost && (hasCommands || preeditBefore != lastComposingPreedit)) {
        composingLost = false
        val versions = ArrayList<String>(sentPreedits.size + 1)
        versions.addAll(sentPreedits)
        if (lastComposingPreedit.isNotEmpty()) versions.add(lastComposingPreedit)
        if (versions.isNotEmpty()) host.onDropStalePreedit(versions)
    }
    val committed = if (hasCommands) drainCommands() else false
    if (!destroyed && h != 0L) {
        val currentPreedit = Native.mobilePreedit(h).orEmpty()
        syncComposingText(currentPreedit, committed)
    }
    if (needsRender) {
        renderDirty()
    }
    val activeH = handle
    if (!destroyed && activeH != 0L) {
        syncChoicePopupOverlay(activeH)
        notifyStripStateIfChanged(activeH)
        updatePredictionPolling(activeH)
    } else {
        choicePopupOverlay.dismiss()
    }
    scheduleTick(nextTickMs)
}

internal fun RustKeyboardView.syncComposingText(currentPreedit: String, committed: Boolean) {
    if (currentPreedit == lastComposingPreedit && !committed) return
    if (currentPreedit.isNotEmpty()) {
        host.onSetComposingText(currentPreedit)
        sentPreedits.addLast(currentPreedit)
        if (sentPreedits.size > MAX_SENT_PREEDITS) sentPreedits.removeFirst()
    } else {
        if (!committed && lastComposingPreedit.isNotEmpty()) {
            host.onClearComposingText()
        }
        sentPreedits.clear()
    }
    lastComposingPreedit = currentPreedit
}

internal fun RustKeyboardView.drainCommands(): Boolean {
    val h = handle
    if (destroyed || h == 0L) return false
    var committed = false
    while (!destroyed && handle == h) {
        val encoded = Native.mobileNextCommand(h) ?: break
        when {
            encoded.startsWith("C:") -> {
                committed = true
                host.onCommitText(encoded.substring(2))
            }
            encoded.startsWith("B:") -> {
                val count = encoded.substring(2).toIntOrNull()?.coerceAtLeast(1) ?: 1
                host.onDeleteBackward(count)
            }
            encoded.startsWith("M:") -> {
                val delta = encoded.substring(2).toIntOrNull() ?: 0
                if (delta != 0) host.onMoveCursor(delta)
            }
            encoded.startsWith("E:") -> host.onEditAction(encoded.substring(2))
            encoded == "X" -> host.onClearBeforeCursor()
            encoded == "N" -> host.onNewline()
            encoded == "G" -> host.onSwitchInputMethod()
            encoded == "H" -> host.onHideKeyboard()
            encoded == "O:S" -> host.onOpenSettings()
            encoded == "O:V" -> host.onOpenVoice()
            encoded == "O:T" -> host.onOpenTranslate()
            encoded == "O:C0" -> host.onOpenClipboard(phrasesFirst = false)
            encoded == "O:C1" -> host.onOpenClipboard(phrasesFirst = true)
            encoded.startsWith("S:") -> {
                val body = encoded.substring(2)
                val eq = body.indexOf('=')
                if (eq > 0) {
                    val key = body.substring(0, eq)
                    val value = body.substring(eq + 1)
                    when (key) {
                        Settings.KEY_LAYOUT -> {
                            Settings.Layout.entries.firstOrNull { it.name == value }?.let {
                                settings = settings.copy(layout = it)
                            }
                        }
                        Settings.KEY_SPLIT_MODE -> {
                            Settings.SplitMode.entries.firstOrNull { it.name == value }?.let {
                                settings = settings.copy(splitMode = it)
                            }
                        }
                        Settings.KEY_TOOLBAR -> {
                            settings = settings.copy(toolbarCsv = value)
                        }
                    }
                    host.onSetSetting(key, value)
                }
            }
            encoded.startsWith("R:") -> {
                val parts = encoded.substring(2).split(':')
                val percent = parts.getOrNull(0)?.toIntOrNull()?.coerceIn(70, 150)
                val commit = parts.getOrNull(1) == "1"
                if (percent != null) {
                    applyLocalHeightPercent(percent)
                    host.onHeightPercentChanged(percent, commit)
                }
            }
            encoded.startsWith("Y:") -> host.onCopyToClipboard(encoded.substring(2))
            encoded == "Z" -> host.onClipboardChanged()
            encoded == "V:H" -> {
                if (!host.onVoiceHoldStart()) {
                    Native.mobileVoiceHoldFallback(h)
                }
            }
            encoded == "V:C" -> voiceActions?.onCancel()
            encoded.startsWith("V:F") && encoded.length >= 5 -> {
                val act = encoded[3] == '1'
                val hide = encoded[4] == '1'
                voiceActions?.onFinish(act = act, hide = hide)
            }
            encoded.startsWith("CI:") -> host.onCommitImage(encoded.substring(3))
            encoded.startsWith("SI:") -> host.onSaveImage(encoded.substring(3))
            encoded.startsWith("CP:") -> {
                val body = encoded.substring(3)
                val sep = body.indexOf(':')
                if (sep > 0) {
                    val back = body.substring(0, sep).toIntOrNull() ?: 0
                    committed = true
                    host.onCommitPair(body.substring(sep + 1), back)
                }
            }
            encoded.startsWith("SK:") -> {
                committed = true
                host.onSkipCloser(encoded.substring(3))
            }
            encoded.startsWith("DP:") -> {
                val pair = encoded.substring(3)
                val firstLen = if (pair.isNotEmpty()) Character.charCount(pair.codePointAt(0)) else 0
                if (firstLen > 0 && pair.length > firstLen) {
                    host.onDeletePair(pair.substring(0, firstLen), pair.substring(firstLen))
                } else {
                    host.onDeleteBackward(1)
                }
            }
            // 提示条由 Rust 画在候选条上
            encoded.startsWith("NT:") -> Unit
            encoded.startsWith("NA:") -> host.onNoticeAction(encoded.substring(3))
            encoded == "PB" -> host.onPrepareBackspace()
            encoded == "DL" -> host.onDeleteLine()
            encoded == "DW" -> host.onDeleteWord()
            encoded.startsWith("DD:") -> {
                val steps = encoded.substring(3).toIntOrNull()?.coerceAtLeast(1) ?: 1
                host.onDeleteDragSteps(steps)
            }
            encoded == "DE" -> host.onEndDeleteDrag()
            encoded == "TG" -> host.onToggleGameKeyboard()
            encoded.startsWith("TH:") -> {
                val heightDp = encoded.substring(3).toFloatOrNull()?.coerceAtLeast(0f) ?: 0f
                applyExtraTopHeight(heightDp)
            }
            encoded.startsWith("TR:") -> {
                val parts = encoded.substring(3).split('\t', limit = 4)
                val seq = parts.getOrNull(0)?.toLongOrNull()
                if (seq != null && parts.size == 4) {
                    host.onTranslateRequest(seq, parts[1], parts[2], parts[3])
                }
            }
            encoded == "TC" -> host.onTranslateCancel()
        }
    }
    return committed
}

internal fun RustKeyboardView.syncChoicePopupOverlay(h: Long) {
    val json = Native.mobileChoicePopupJson(h)
    if (json.isNullOrEmpty()) {
        choicePopupOverlay.dismiss()
        return
    }
    choicePopupOverlay.showOrUpdate(json)
}
