package app.qingjian.inputmethod.service

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.view.KeyEvent
import android.widget.Toast
import app.qingjian.inputmethod.R
import app.qingjian.inputmethod.clipboard.sync.ClipboardSync
import app.qingjian.inputmethod.keyboard.RustKeyboardView
import app.qingjian.inputmethod.keyboard.applyDeleteDragStep
import app.qingjian.inputmethod.keyboard.applyDeleteLine
import app.qingjian.inputmethod.keyboard.applyDeleteWord
import app.qingjian.inputmethod.keyboard.finishDeleteDrag
import app.qingjian.inputmethod.keyboard.offerUndoClear
import app.qingjian.inputmethod.keyboard.openClipboardPanel
import app.qingjian.inputmethod.keyboard.openTranslateBar
import app.qingjian.inputmethod.keyboard.setBeforeBackspace
import app.qingjian.inputmethod.panel.CursorMove
import app.qingjian.inputmethod.panel.PanelKind
import app.qingjian.inputmethod.service.QingjianInputMethodService.Companion.MAX_RUST_CLEAR
import app.qingjian.inputmethod.service.QingjianInputMethodService.Companion.MAX_RUST_LINE
import app.qingjian.inputmethod.service.QingjianInputMethodService.Companion.MAX_RUST_WORD
import app.qingjian.inputmethod.settings.Settings
import app.qingjian.inputmethod.settings.page.CloudSettingsActivity
import app.qingjian.inputmethod.translate.TranslateLanguage

/** 自绘键盘回调到输入法服务：上屏、删除、光标、组句文字、设置写回、面板与宿主跳转。 */
internal class RustKeyboardHost(private val service: QingjianInputMethodService) : RustKeyboardView.Host {
    override fun onCommitText(text: String) {
        service.beforeRustBackspace = null
        service.hideRustNotice()
        service.connection?.commitText(text, 1)
    }

    override fun onDeleteBackward(count: Int) {
        service.hideRustNotice()
        val ic = service.connection ?: return
        if (service.editor == null && service.cursor.hasSelection) {
            ic.commitText("", 1)
        } else if (count == 1) {
            // 单格退格发 KEYCODE_DEL，正确按字形簇整删 Emoji / 代理对
            service.sendKey(KeyEvent.KEYCODE_DEL)
        } else {
            ic.deleteSurroundingText(count, 0)
        }
    }

    override fun onMoveCursor(delta: Int) {
        service.beforeRustBackspace = null
        if (service.editor != null) {
            val code = if (delta < 0) KeyEvent.KEYCODE_DPAD_LEFT else KeyEvent.KEYCODE_DPAD_RIGHT
            repeat(kotlin.math.abs(delta)) { service.sendKey(code) }
            return
        }
        val move = if (delta < 0) CursorMove.LEFT else CursorMove.RIGHT
        repeat(kotlin.math.abs(delta)) {
            service.moveCursor(move, selecting = false)
        }
    }

    override fun onEditAction(code: String) {
        when (code) {
            "ALL" -> service.editText(android.R.id.selectAll)
            "COPY" -> service.editText(android.R.id.copy)
            "CUT" -> service.editText(android.R.id.cut)
            "PASTE" -> service.editText(android.R.id.paste)
            else -> if (code.length == 2) {
                val selecting = code[1] == '1'
                val move = when (code[0]) {
                    'U' -> CursorMove.UP
                    'D' -> CursorMove.DOWN
                    'L' -> CursorMove.LEFT
                    'R' -> CursorMove.RIGHT
                    'S' -> CursorMove.START
                    'E' -> CursorMove.END
                    else -> return
                }
                service.moveCursor(move, selecting)
            }
        }
    }

    override fun onClearBeforeCursor() {
        val ic = service.connection ?: return
        val remaining = ic.getTextBeforeCursor(MAX_RUST_CLEAR, 0)?.toString().orEmpty()
        val removed = service.beforeRustBackspace?.takeIf { it.startsWith(remaining) } ?: remaining
        service.beforeRustBackspace = null
        if (remaining.isNotEmpty()) {
            ic.deleteSurroundingText(remaining.length, 0)
        }
        if (removed.isNotEmpty()) {
            service.rustKeyboard?.offerUndoClear(removed)
        }
    }

    override fun onNewline() {
        if (service.editor != null) {
            service.sendKey(KeyEvent.KEYCODE_ENTER)
        } else if (!service.performEditorAction()) {
            service.sendDownUpKeyEvents(KeyEvent.KEYCODE_ENTER)
        }
    }

    override fun onSwitchInputMethod() {
        service.switchInputMethod()
    }

    override fun onHideKeyboard() {
        service.requestHideSelf(0)
    }

    override fun onOpenSettings() {
        service.openSettings()
    }

    override fun onOpenVoice() {
        service.voice.start(holding = false)
    }

    override fun onOpenTranslate() {
        if (!service.cloud.sync(translate = true)) {
            service.needsSetup(
                service.getString(R.string.translate_needs_setup),
                CloudSettingsActivity::class.java,
            )
            return
        }
        val settings = Settings.load(service)
        val initialSource = TranslateLanguage.of(settings.translateSource, TranslateLanguage.CHINESE)
        val defaultTarget = TranslateLanguage.of(settings.inputOptions.learningLanguage, TranslateLanguage.ENGLISH)
            .takeIf { it != initialSource }
            ?: if (initialSource == TranslateLanguage.CHINESE) TranslateLanguage.ENGLISH else TranslateLanguage.CHINESE
        val initialTarget = TranslateLanguage.of(settings.translateTarget, defaultTarget)
        service.rustKeyboard?.openTranslateBar(initialSource.code, initialTarget.code)
    }

    override fun onOpenClipboard(phrasesFirst: Boolean) {
        service.rustKeyboard?.openClipboardPanel(phrasesFirst)
    }

    override fun onSetSetting(key: String, value: String) {
        val prefs = Settings.preferences(service)
        val isBool = value == "true" || value == "false"
        if (key == Settings.KEY_FULLSCREEN) {
            service.reopenPanel = PanelKind.FUNCTIONS
            prefs.edit().putBoolean(key, value == "true").apply()
            return
        }
        service.writeSettings {
            if (isBool) {
                prefs.edit().putBoolean(key, value == "true").commit()
            } else {
                prefs.edit().putString(key, value).commit()
            }
        }
    }

    override fun onHeightPercentChanged(percent: Int, commit: Boolean) {
        if (commit) {
            service.writeSettings {
                Settings.preferences(service)
                    .edit()
                    .putInt(Settings.KEY_HEIGHT, percent)
                    .commit()
            }
        }
    }

    override fun onCopyToClipboard(text: String) {
        val manager = service.getSystemService(ClipboardManager::class.java) ?: return
        manager.setPrimaryClip(ClipData.newPlainText("qingjian", text))
        Toast.makeText(service, "已复制", Toast.LENGTH_SHORT).show()
    }

    override fun onClipboardChanged() {
        ClipboardSync.changed()
    }

    override fun onVoiceHoldStart(): Boolean = service.voice.start(holding = true)

    override fun onRequestSurrounding(): Pair<String, String>? {
        if (service.editor != null) return null
        val ic = service.currentInputConnection ?: return null
        val before = ic.getTextBeforeCursor(80, 0)?.toString().orEmpty()
        val after = ic.getTextAfterCursor(40, 0)?.toString().orEmpty()
        return before to after
    }

    override fun onCommitImage(path: String) {
        service.commitImage(path)
    }

    override fun onSaveImage(path: String) {
        service.saveImage(path)
    }

    override fun onCommitPair(text: String, back: Int) {
        service.hideRustNotice()
        val ic = service.connection ?: return
        val clamped = back.coerceIn(0, text.length)
        val left = text.dropLast(clamped)
        val right = text.takeLast(clamped)
        ic.beginBatchEdit()
        ic.commitText(left, 1)
        ic.commitText(right, 0)
        ic.endBatchEdit()
        if (clamped > 0) {
            val before = ic.getTextBeforeCursor(text.length, 0)?.toString()
            val misplaced = before == text && (left != right || ic.getTextAfterCursor(right.length, 0)?.toString() != right)
            if (misplaced) {
                repeat(Character.codePointCount(right, 0, right.length)) {
                    service.sendKey(KeyEvent.KEYCODE_DPAD_LEFT)
                }
            }
        }
    }

    override fun onSkipCloser(closer: String) {
        service.hideRustNotice()
        val ic = service.connection ?: return
        if (ic.getTextAfterCursor(closer.length, 0)?.toString() == closer) {
            ic.beginBatchEdit()
            ic.deleteSurroundingText(0, closer.length)
            ic.commitText(closer, 1)
            ic.endBatchEdit()
        } else {
            ic.commitText(closer, 1)
        }
    }

    override fun onDeletePair(open: String, close: String) {
        service.hideRustNotice()
        val ic = service.connection ?: return
        if (service.editor == null && service.cursor.hasSelection) {
            ic.commitText("", 1)
        } else if (
            ic.getTextBeforeCursor(open.length, 0)?.toString() == open &&
            ic.getTextAfterCursor(close.length, 0)?.toString() == close
        ) {
            ic.deleteSurroundingText(open.length, close.length)
        } else {
            service.sendKey(KeyEvent.KEYCODE_DEL)
        }
    }

    override fun onDropStalePreedit(versions: List<String>) {
        val ic = service.connection ?: return
        val maxLen = versions.maxOfOrNull { it.length } ?: return
        if (maxLen <= 0) return
        val before = ic.getTextBeforeCursor(maxLen, 0)?.toString() ?: return
        val stale = versions.filter { before.endsWith(it) }.maxByOrNull { it.length } ?: return
        ic.deleteSurroundingText(stale.length, 0)
    }

    override fun onSetComposingText(preedit: String) {
        service.hideRustNotice()
        service.connection?.setComposingText(preedit, 1)
    }

    override fun onClearComposingText() {
        val ic = service.connection ?: return
        ic.beginBatchEdit()
        ic.setComposingText("", 1)
        ic.finishComposingText()
        ic.endBatchEdit()
    }

    override fun onFinishComposingText() {
        service.connection?.finishComposingText()
    }

    override fun onNoticeAction(actionId: String) {
        if (actionId.isEmpty()) return
        runCatching {
            val page = Class.forName(actionId)
            service.startActivity(Intent(service, page).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        }
    }

    override fun onPrepareBackspace() {
        val snapshot = service.connection?.getTextBeforeCursor(MAX_RUST_CLEAR, 0)?.toString()
        service.beforeRustBackspace = snapshot
        service.rustKeyboard?.setBeforeBackspace(snapshot)
    }

    override fun onDeleteLine() {
        val ic = service.connection ?: return
        val remaining = ic.getTextBeforeCursor(MAX_RUST_LINE, 0)?.toString().orEmpty()
        service.beforeRustBackspace = null
        val toDelete = service.rustKeyboard?.applyDeleteLine(remaining).orEmpty()
        if (toDelete.isNotEmpty()) {
            ic.deleteSurroundingText(toDelete.length, 0)
        }
    }

    override fun onDeleteWord() {
        val ic = service.connection ?: return
        val remaining = ic.getTextBeforeCursor(MAX_RUST_WORD, 0)?.toString().orEmpty()
        service.beforeRustBackspace = null
        val toDelete = service.rustKeyboard?.applyDeleteWord(remaining).orEmpty()
        if (toDelete.isNotEmpty()) {
            ic.deleteSurroundingText(toDelete.length, 0)
        }
    }

    override fun onDeleteDragSteps(steps: Int) {
        val ic = service.connection ?: return
        repeat(steps) {
            val remaining = ic.getTextBeforeCursor(MAX_RUST_WORD, 0)?.toString().orEmpty()
            val toDelete = service.rustKeyboard?.applyDeleteDragStep(remaining) ?: return
            if (toDelete.isNotEmpty()) {
                ic.deleteSurroundingText(toDelete.length, 0)
            }
        }
    }

    override fun onEndDeleteDrag() {
        val now = service.connection?.getTextBeforeCursor(MAX_RUST_CLEAR, 0)?.toString().orEmpty()
        service.beforeRustBackspace = null
        service.rustKeyboard?.finishDeleteDrag(now)
    }

    override fun onToggleGameKeyboard() {
        service.game.toggle()
    }

    override fun onTranslateRequest(seq: Long, source: String, target: String, text: String) {
        service.rustTranslate.request(seq, source, target, text)
    }

    override fun onTranslateCancel() {
        service.rustTranslate.cancel()
    }
}
