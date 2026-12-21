//! 回车键与语音动作键执行输入框动作。

package app.qingjian.inputmethod.service

import android.view.inputmethod.EditorInfo
import app.qingjian.inputmethod.service.input.resolveEnterAction

/**
 * 回车键与语音面板动作键执行输入框动作：按 [resolveEnterAction] 解析；解析不出动作时交给系统的缺省处理。
 * 编辑条开着时不执行，返回 false 让调用方换行。
 */
internal fun QingjianInputMethodService.dispatchEditorAction(forDedicatedAction: Boolean): Boolean {
    if (editor != null) return false
    val info = currentInputEditorInfo ?: return false
    val resolved = info.resolveEnterAction(
        enterSendsMessage = enterSendsMessage,
        forDedicatedAction = forDedicatedAction,
    ) ?: return sendDefaultEditorAction(true)
    val declaredAction = info.imeOptions and EditorInfo.IME_MASK_ACTION
    if (!resolved.ignoreNoEnterFlag && resolved.actionId == declaredAction) {
        return sendDefaultEditorAction(true)
    }
    return currentInputConnection?.performEditorAction(resolved.actionId) == true
}
