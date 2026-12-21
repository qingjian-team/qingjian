//! 设置改动落到开着的键盘上：能就地同步的就同步，其余重建输入视图。

package app.qingjian.inputmethod.service

import app.qingjian.inputmethod.core.InputOptions
import app.qingjian.inputmethod.keyboard.setGameKeyboard
import app.qingjian.inputmethod.service.input.enterLabel
import app.qingjian.inputmethod.settings.GameKeyboard
import app.qingjian.inputmethod.settings.Settings

/** 设置页改了就同步或重建键盘，开着键盘能马上看到。 */
internal fun QingjianInputMethodService.onSettingChanged(key: String?) {
    contacts.sync()
    if (writingSettings) return
    val next = Settings.load(this)
    enterSendsMessage = next.enterSendsMessage
    enterLabel = currentInputEditorInfo?.enterLabel(enterSendsMessage)
    panel?.keyboard?.enterLabel = editor?.enterLabel ?: enterLabel
    if (key == Settings.KEY_RUST_KEYBOARD) {
        engine.setLightweight(next.rustKeyboard)
    }
    val rust = rustKeyboard
    val needsRebuild = key == Settings.KEY_RUST_KEYBOARD ||
        key == Settings.KEY_FULLSCREEN ||
        key == Settings.KEY_BOTTOM_LEFT ||
        key == Settings.KEY_BOTTOM_RIGHT ||
        key == Settings.KEY_THEME ||
        key == Settings.KEY_APPEARANCE ||
        key == Settings.KEY_TEXT_SIZE ||
        key == GameKeyboard.KEY_ENABLED ||
        key == GameKeyboard.KEY_TRANSPARENCY ||
        key == GameKeyboard.KEY_SIZE ||
        key == GameKeyboard.KEY_GLOSSES ||
        key == GameKeyboard.KEY_APPS
    if (rust != null && !needsRebuild) {
        if (next.rustKeyboard) {
            cloud.sync(next)
            val floating = game.packageName != null
            val gameSettings = if (floating) GameKeyboard.load(this) else null
            val effective = if (gameSettings != null) {
                val base = next.copy(
                    heightPercent = gameSettings.size.heightPercent,
                    fullscreenAdapt = false,
                )
                if (!gameSettings.glosses) {
                    base.copy(inputOptions = base.inputOptions.copy(learningLanguage = InputOptions.LEARNING_OFF))
                } else {
                    base
                }
            } else {
                next
            }
            rust.syncSettings(effective, floating || effective.appearance.dark(this))
            rust.setReturnLabel(editor?.enterLabel ?: enterLabel)
            rust.setGameKeyboard(game.enabledHere)
            val targetStripH = rust.stripHeightPx
            rustInlineSuggestions?.let { host ->
                if (host.layoutParams?.height != targetStripH) {
                    host.layoutParams?.height = targetStripH
                    host.requestLayout()
                }
            }
            rustNotice?.view?.let { bar ->
                if (bar.layoutParams?.height != targetStripH) {
                    bar.layoutParams?.height = targetStripH
                    bar.requestLayout()
                }
            }
            return
        }
    }
    setInputView(onCreateInputView())
}
