package app.qingjian.inputmethod.service.input

import app.qingjian.inputmethod.keyboard.KeyboardView
import app.qingjian.inputmethod.keyboard.layout.Key
import app.qingjian.inputmethod.voice.VoiceInput

/**
 * 键盘手势的落点：`KeyboardView.Listener` 的实现，把按键、滑行、删除键的拖删与放回、
 * 空格的语音手势转给 [Composer] 与 [VoiceInput]。
 *
 * 原来这一组 override 直接铺在 `QingjianInputMethodService` 上，那个文件过了 800 行；
 * 这里只做转发：输入逻辑仍在 [Composer]（删除键的记账见 `ComposerDrag`），语音状态仍在 [VoiceInput]。
 */
internal class KeyboardGestures(
    private val composer: Composer,
    private val voice: VoiceInput,
) : KeyboardView.Listener {
    override fun onKey(key: Key, repeat: Boolean) = composer.onKey(key, repeat)

    override fun onKeyChoice(text: String) = composer.onKeyChoice(text)

    override fun onLanguageChoice(index: Int) = composer.chooseLanguage(Language.entries[index])

    override fun onCursorMove(steps: Int) = composer.moveCursor(steps)

    override fun onSideItem(item: String) = composer.onSideItem(item)

    override fun onSwipe(input: String) = composer.onSwipe(input)

    override fun onBackspaceDown() = composer.onBackspaceDown()

    override fun onClearBefore() = composer.clearBefore()

    override fun onDeleteLine() = composer.deleteLine()

    override fun onDeleteWord() = composer.deleteWord()

    override fun onBeginDeleteDrag() = composer.beginDeleteDrag()

    override fun onMoveDeletePointer(steps: Int) = composer.moveDeletePointer(steps)

    override fun onEndDeleteDrag() = composer.endDeleteDrag()

    override fun onVoiceHold(): Boolean = voice.start(holding = true)

    override fun onVoiceDrag(screenX: Float, screenY: Float) = voice.drag(screenX, screenY)

    override fun onVoiceRelease(cancel: Boolean) = voice.release(cancel)
}
